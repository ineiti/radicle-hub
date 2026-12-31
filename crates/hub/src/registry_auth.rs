//! Registry auth for the v1 OCI registry (spec/architecture/registry.md):
//! pull is public; push (write methods) requires a bearer/basic token issued
//! by the engine per CI job, bound to the repo's image namespace
//! (`<hub-domain>/<repo-alias>`). Token = HMAC-SHA256(shared secret, alias),
//! shared secret lives in HUB_DATA/registry-secret (written by the engine).
//!
//! Caddy's `forward_auth` on /v2/* calls GET /auth/registry with the original
//! method/path; 2xx lets the request through to the registry.

use axum::{
    extract::State,
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Router,
};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::api::AppState;

type HmacSha256 = Hmac<Sha256>;

pub fn router() -> Router<AppState> {
    Router::new().route("/auth/registry", any(check))
}

fn shared_secret(_state: &AppState) -> Option<Vec<u8>> {
    let p = crate::serve::data_dir().join("registry-secret");
    let s = std::fs::read_to_string(p).ok()?;
    Some(s.trim().as_bytes().to_vec())
}

fn token_for(secret: &[u8], alias: &str) -> String {
    let mut m = HmacSha256::new_from_slice(secret).unwrap();
    m.update(b"ci-push:");
    m.update(alias.as_bytes());
    hex::encode(m.finalize().into_bytes())
}

fn extract_alias(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/v2/")?;
    for marker in ["/blobs/", "/manifests/"] {
        if let Some(pos) = rest.find(marker) {
            return Some(rest[..pos].to_string());
        }
    }
    None
}

async fn check(State(state): State<AppState>, method: Method, headers: HeaderMap, uri: axum::http::Uri) -> Response {
    // behind Caddy forward_auth the original method/path arrive as X-Forwarded-*
    let fwd_method = headers.get("x-forwarded-method").and_then(|v| v.to_str().ok()).unwrap_or(method.as_str());
    let fwd_uri = headers.get("x-forwarded-uri").and_then(|v| v.to_str().ok()).unwrap_or(uri.path());
    // reads are public
    if fwd_method == "GET" || fwd_method == "HEAD" {
        return StatusCode::OK.into_response();
    }
    let Some(secret) = shared_secret(&state) else {
        return (StatusCode::SERVICE_UNAVAILABLE, "registry secret not ready").into_response();
    };
    let Some(alias) = extract_alias(fwd_uri) else {
        return (StatusCode::BAD_REQUEST, "bad registry path").into_response();
    };
    let auth = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    let token: Option<String> = if let Some(t) = auth.strip_prefix("Bearer ") {
        Some(t.to_string())
    } else if let Some(b) = auth.strip_prefix("Basic ") {
        // docker sends Basic base64(user:pass); the password is the token
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b)
            .ok()
            .and_then(|raw| String::from_utf8(raw).ok())
            .and_then(|s| s.split_once(':').map(|(_, p)| p.to_string()))
    } else {
        None
    };
    match token {
        Some(t) if t == token_for(&secret, &alias) => StatusCode::OK.into_response(),
        _ => (StatusCode::UNAUTHORIZED, "push requires a CI job token").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_extraction() {
        assert_eq!(extract_alias("/v2/demo/manifests/v1"), Some("demo".into()));
        assert_eq!(extract_alias("/v2/tools/demo/blobs/sha256:abc"), Some("tools/demo".into()));
        assert_eq!(extract_alias("/v2/"), None);
    }

    #[test]
    fn token_binding() {
        let secret = b"secret";
        let t = token_for(secret, "demo");
        assert_eq!(t, token_for(secret, "demo"));
        assert_ne!(t, token_for(secret, "other"));
    }
}
