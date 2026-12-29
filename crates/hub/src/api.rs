//! Hub API v1 (reads): /api/hub/v1/... — spec/architecture/api.md#v1-hub-api.
//! v1 serves repos, branches/tags, commits, tree/blob/raw, archives and CI
//! runs (CI in phase 5). Repos are read from local Radicle storage via git.

use anyhow::{anyhow, Result};
use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Json, Response},
    routing::get,
    Router,
};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use crate::index::Index;
use crate::reconcile::Reconciler;

#[derive(Clone)]
pub struct AppState {
    pub home: PathBuf,
    pub index: Arc<Index>,
    pub reconciler: Arc<Reconciler>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/hub/v1/openapi.json", get(openapi))
        .route("/api/hub/v1/repos", get(list_repos))
        .route("/api/hub/v1/repos/{*rest}", get(repo_route))
        .with_state(state)
}

/// v1 admin status (behind the admin guard in serve.rs): config head, hub DID, repos.
pub async fn admin_status(State(state): State<AppState>, _headers: HeaderMap) -> Response {
    let repos = state.index.repos().unwrap_or_default();
    Json(serde_json::json!({
        "config_head": state.index.get_meta("config_head").ok().flatten(),
        "hub_did": state.reconciler.hub_did,
        "repos": repos.into_iter().map(|r| serde_json::json!({
            "alias": r.alias, "rid": r.rid, "visibility": r.visibility, "ci_enabled": r.ci_enabled,
        })).collect::<Vec<_>>(),
    }))
    .into_response()
}

fn git(state: &AppState, rid: &str, args: &[&str]) -> Result<String> {
    let dir = crate::git::repo_dir(&state.home, rid);
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(&dir)
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(anyhow!(
            "git {:?}: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Resolve a repo path segment (alias, `rad:…` or `r/<rid>`) to a RID using the index.
pub fn resolve_repo(state: &AppState, spec: &str) -> Option<String> {
    if let Some(rid) = spec.strip_prefix("rad:") {
        return Some(format!("rad:{rid}"));
    }
    if let Some(rid) = spec.strip_prefix("r/") {
        return Some(format!("rad:{rid}"));
    }
    let repos = state.index.repos().ok()?;
    repos.into_iter().find(|r| r.alias == spec).map(|r| r.rid)
}

/// Split `{repo}/…rest` — repo may be a multi-segment alias.
fn split_repo<'a>(state: &AppState, rest: &'a str) -> Option<(String, &'a str)> {
    let repos = state.index.repos().ok()?;
    let mut aliases: Vec<&str> = repos.iter().map(|r| r.alias.as_str()).collect();
    aliases.sort_by_key(|a| std::cmp::Reverse(a.len()));
    for a in aliases {
        if rest == a {
            let rid = repos.iter().find(|r| r.alias == a).unwrap().rid.clone();
            return Some((rid, ""));
        }
        if let Some(sub) = rest.strip_prefix(&format!("{a}/")) {
            let rid = repos.iter().find(|r| r.alias == a).unwrap().rid.clone();
            return Some((rid, sub));
        }
    }
    if rest.starts_with("rad:") {
        let (rid, sub) = rest.split_once('/').unwrap_or((rest, ""));
        return Some((rid.to_string(), sub));
    }
    None
}

#[derive(Serialize)]
struct RepoJson {
    alias: String,
    rid: String,
    visibility: String,
    ci_enabled: bool,
    head: Option<String>,
    html_url: String,
}

async fn list_repos(State(state): State<AppState>) -> Response {
    match state.index.repos() {
        Ok(rows) => {
            let items: Vec<RepoJson> = rows
                .into_iter()
                .map(|r| RepoJson {
                    html_url: format!("/{}", r.alias),
                    alias: r.alias,
                    rid: r.rid,
                    visibility: r.visibility,
                    ci_enabled: r.ci_enabled,
                    head: r.head,
                })
                .collect();
            Json(serde_json::json!({ "items": items })).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")).into_response(),
    }
}

async fn repo_route(State(state): State<AppState>, Path(rest): Path<String>) -> Response {
    let Some((rid, sub)) = split_repo(&state, &rest) else {
        return (StatusCode::NOT_FOUND, "repo not found").into_response();
    };
    if sub.is_empty() {
        return match state.index.repos() {
            Ok(rows) => match rows.into_iter().find(|r| r.rid == rid) {
                Some(r) => Json(serde_json::json!({
                    "alias": r.alias, "rid": r.rid, "visibility": r.visibility,
                    "ci_enabled": r.ci_enabled, "head": r.head, "html_url": format!("/{}", r.alias),
                }))
                .into_response(),
                None => (StatusCode::NOT_FOUND, "repo not found").into_response(),
            },
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")).into_response(),
        };
    }
    let parts: Vec<&str> = sub.splitn(2, '/').collect();
    match parts[0] {
        "branches" => refs(&state, &rid, "heads"),
        "tags" => refs(&state, &rid, "tags"),
        "commits" => commits(&state, &rid, parts.get(1).copied()),
        "tree" => tree(&state, &rid, parts.get(1).copied().unwrap_or("")),
        "blob" => blob(&state, &rid, parts.get(1).copied().unwrap_or("")),
        "raw" => raw(&state, &rid, parts.get(1).copied().unwrap_or("")),
        "archive" => archive(&state, &rid, parts.get(1).copied().unwrap_or("")),
        "actions" => actions(&state, &rid, parts.get(1).copied().unwrap_or("")),
        _ => (StatusCode::NOT_FOUND, "unknown resource").into_response(),
    }
}

/// CI runs and logs: the engine writes runs.json + logs/ into the shared
/// HUB_DATA volume; the hub serves them read-only (spec/ci/ci.md).
fn actions(state: &AppState, rid: &str, rest: &str) -> Response {
    let alias = state
        .index
        .repos()
        .ok()
        .and_then(|rows| rows.into_iter().find(|r| r.rid == rid).map(|r| r.alias));
    let Some(alias) = alias else {
        return (StatusCode::NOT_FOUND, "repo not found").into_response();
    };
    let data = crate::serve::data_dir();
    if rest == "runs" || rest == "runs/" {
        let path = data.join("runs.json");
        return match std::fs::read_to_string(&path) {
            Ok(body) => {
                // filter to this repo
                let v: serde_json::Value = serde_json::from_str(&body).unwrap_or(serde_json::json!({"runs":[]}));
                let mut runs = v["runs"].as_array().cloned().unwrap_or_default();
                runs.retain(|r| r["repo"] == alias);
                Json(serde_json::json!({ "items": runs })).into_response()
            }
            Err(_) => Json(serde_json::json!({ "items": [] })).into_response(),
        };
    }
    // runs/{id}/jobs/{job}/log
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() == 5 && parts[0] == "runs" && parts[2] == "jobs" && parts[4] == "log" {
        let run_id = parts[1];
        let job = parts[3];
        let path = data.join("logs").join(run_id).join(format!("{job}.log"));
        return match std::fs::read_to_string(&path) {
            Ok(log) => Response::builder()
                .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
                .body(Body::from(log))
                .unwrap()
                .into_response(),
            Err(_) => (StatusCode::NOT_FOUND, "log not found").into_response(),
        };
    }
    (StatusCode::NOT_FOUND, "unknown actions resource").into_response()
}

fn refs(state: &AppState, rid: &str, kind: &str) -> Response {
    match git(state, rid, &["for-each-ref", &format!("refs/{kind}/"), "--format=%(refname:short) %(objectname)"]) {
        Ok(out) => {
            let items: Vec<serde_json::Value> = out
                .lines()
                .filter_map(|l| {
                    let (name, oid) = l.split_once(' ')?;
                    Some(serde_json::json!({ "name": name, "commit": oid }))
                })
                .collect();
            Json(serde_json::json!({ "items": items })).into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, format!("{e:#}")).into_response(),
    }
}

fn commits(state: &AppState, rid: &str, since: Option<&str>) -> Response {
    let r#ref = since.unwrap_or("HEAD");
    let fmt = "%H%x00%an%x00%ae%x00%at%x00%s";
    match git(state, rid, &["log", &format!("--pretty=format:{fmt}"), "-n", "100", r#ref]) {
        Ok(out) => {
            let items: Vec<serde_json::Value> = out
                .lines()
                .filter(|l| !l.is_empty())
                .map(|l| {
                    let f: Vec<&str> = l.split('\0').collect();
                    serde_json::json!({
                        "sha": f[0], "author": { "name": f[1], "email": f[2] },
                        "timestamp": f[3].parse::<i64>().unwrap_or(0), "message": f.get(4).unwrap_or(&""),
                    })
                })
                .collect();
            Json(serde_json::json!({ "items": items })).into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, format!("{e:#}")).into_response(),
    }
}

/// `tree/{ref}/{*path}` — but ref may itself contain slashes; v1: ref is a single
/// path segment (sha or simple branch). Parse: after "tree/", the ref ends at the
/// next "/" — callers needing slashed refs use a sha.
fn parse_ref_path(rest: &str) -> (&str, &str) {
    match rest.split_once('/') {
        Some((r, p)) => (r, p),
        None => (rest, ""),
    }
}

fn tree(state: &AppState, rid: &str, rest: &str) -> Response {
    let (r#ref, path) = parse_ref_path(rest);
    let spec = if path.is_empty() { r#ref.to_string() } else { format!("{ref}:{path}") };
    match git(state, rid, &["ls-tree", "--long", &spec]) {
        Ok(out) => {
            let items: Vec<serde_json::Value> = out
                .lines()
                .filter_map(|l| {
                    // <mode> <type> <oid> <size>\t<name>
                    let (meta, name) = l.split_once('\t')?;
                    let f: Vec<&str> = meta.split_whitespace().collect();
                    Some(serde_json::json!({
                        "mode": f[0], "type": f[1], "oid": f[2], "size": f[3].parse::<i64>().unwrap_or(0), "path": name,
                    }))
                })
                .collect();
            Json(serde_json::json!({ "items": items })).into_response()
        }
        Err(e) => (StatusCode::NOT_FOUND, format!("{e:#}")).into_response(),
    }
}

fn blob(state: &AppState, rid: &str, rest: &str) -> Response {
    let (r#ref, path) = parse_ref_path(rest);
    let dir = crate::git::repo_dir(&state.home, rid);
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(&dir)
        .args(["cat-file", "blob", &format!("{ref}:{path}")])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            use base64::Engine;
            Json(serde_json::json!({
                "encoding": "base64",
                "content": base64::engine::general_purpose::STANDARD.encode(&o.stdout),
                "size": o.stdout.len(),
            }))
            .into_response()
        }
        _ => (StatusCode::NOT_FOUND, "blob not found").into_response(),
    }
}

fn raw(state: &AppState, rid: &str, rest: &str) -> Response {
    let (r#ref, path) = parse_ref_path(rest);
    let dir = crate::git::repo_dir(&state.home, rid);
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(&dir)
        .args(["cat-file", "blob", &format!("{ref}:{path}")])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let mut headers = HeaderMap::new();
            // raw content: sandboxed opaque origin, no cookies (spec/architecture/web-security.md)
            headers.insert(
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static("sandbox; default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'"),
            );
            headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            let mut resp = Response::builder()
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .body(Body::from(o.stdout))
                .unwrap();
            resp.headers_mut().extend(headers);
            resp.into_response()
        }
        _ => (StatusCode::NOT_FOUND, "raw not found").into_response(),
    }
}

fn archive(state: &AppState, rid: &str, rest: &str) -> Response {
    let r#ref = rest.strip_suffix(".tar.gz").unwrap_or(rest);
    let dir = crate::git::repo_dir(&state.home, rid);
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(&dir)
        .args(["archive", "--format=tar.gz", r#ref])
        .output();
    match out {
        Ok(o) if o.status.success() => Response::builder()
            .header(header::CONTENT_TYPE, "application/gzip")
            .header(header::CONTENT_DISPOSITION, "attachment")
            .body(Body::from(o.stdout))
            .unwrap()
            .into_response(),
        _ => (StatusCode::NOT_FOUND, "archive failed").into_response(),
    }
}

async fn openapi() -> Json<serde_json::Value> {
    // v1: minimal document; the full OpenAPI 3.1 is generated from handlers in later phases
    Json(serde_json::json!({
        "openapi": "3.1.0",
        "info": { "title": "Radicle Hub API", "version": "v1" },
        "paths": {
            "/repos": { "get": { "summary": "List repos known to the hub" } },
            "/repos/{repo}": { "get": { "summary": "Repo detail" } },
            "/repos/{repo}/branches": { "get": {} },
            "/repos/{repo}/tags": { "get": {} },
            "/repos/{repo}/commits": { "get": {} },
            "/repos/{repo}/tree/{ref}/{path}": { "get": {} },
            "/repos/{repo}/blob/{ref}/{path}": { "get": {} },
            "/repos/{repo}/raw/{ref}/{path}": { "get": {} },
            "/repos/{repo}/archive/{ref}.tar.gz": { "get": {} }
        }
    }))
}

/// Security headers on all API responses (spec/architecture/web-security.md).
pub fn security_headers(headers: &mut HeaderMap) {
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
        "default-src 'self'; script-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
    ));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
}
