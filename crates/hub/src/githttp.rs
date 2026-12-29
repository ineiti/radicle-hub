//! Read-only git smart-HTTP (`/<alias>.git/...`) via `git http-backend` (CGI).
//! Spec: spec/ui/urls-and-ids.md#git-urls. Used by HTTPS users and CI checkout.

use axum::{
    body::Body,
    extract::{Path, RawQuery, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
};
use std::process::Stdio;

use crate::api::AppState;

pub async fn handle(
    State(state): State<AppState>,
    method: Method,
    Path(path): Path<String>,
    RawQuery(qs): RawQuery,
    headers: HeaderMap,
    body: Body,
) -> Response {
    // path looks like `<alias>.git/info/refs` or `<alias>.git/git-upload-pack`
    let path = path.trim_start_matches('/');
    let Some((alias_git, info)) = path.split_once(".git/") else {
        return (StatusCode::NOT_FOUND, "not a git URL").into_response();
    };
    let alias = alias_git;
    let Some(rid) = crate::api::resolve_repo(&state, alias) else {
        return (StatusCode::NOT_FOUND, "repo not found").into_response();
    };
    let hex = rid.trim_start_matches("rad:");
    let storage = state.home.join("storage");
    let project_root = storage.to_str().unwrap().to_string();
    let path_info = format!("/{hex}/{info}");

    let mut cmd = tokio::process::Command::new("git");
    cmd.arg("http-backend")
        .env("GIT_PROJECT_ROOT", &project_root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("PATH_INFO", &path_info)
        .env("REQUEST_METHOD", method.as_str())
        .env("QUERY_STRING", qs.unwrap_or_default())
        .env("REMOTE_USER", "")
        .env("CONTENT_TYPE", headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or(""))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // pass through the query string from the original URI is handled by axum? we get Path only;
    // for info/refs the query (service=git-upload-pack) matters, so rebuild it:
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    };
    let body_bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap_or_default();
    use tokio::io::AsyncWriteExt;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&body_bytes).await;
        drop(stdin);
    }
    let out = match child.wait_with_output().await {
        Ok(o) => o,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e}")).into_response(),
    };
    // parse CGI headers from stdout
    let stdout = out.stdout;
    let (head, body) = match stdout.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(pos) => (&stdout[..pos], &stdout[pos + 4..]),
        None => (stdout.as_slice(), &[][..]),
    };
    let head = String::from_utf8_lossy(head);
    let mut status = StatusCode::OK;
    let mut resp_headers = HeaderMap::new();
    for line in head.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            if k == "status" {
                if let Ok(code) = v.parse::<u16>() {
                    status = StatusCode::from_u16(code).unwrap_or(StatusCode::OK);
                }
            } else if let Ok(hv) = HeaderValue::from_str(v) {
                if let Ok(hk) = k.parse::<header::HeaderName>() {
                    resp_headers.insert(hk, hv);
                }
            }
        }
    }
    let mut resp = Response::builder()
        .status(status)
        .body(Body::from(body.to_vec()))
        .unwrap();
    resp.headers_mut().extend(resp_headers);
    resp
}
