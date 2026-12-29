//! `hub serve`: reconciler loop + HTTP listener (web UI + Hub API on HUB_LISTEN,
//! git smart-HTTP at /<alias>.git/...). Spec: spec/deployment/deployment.md.

use anyhow::{Context, Result};
use axum::{
    body::Body,
    http::{HeaderMap, Request},
    middleware,
    routing::get,
    Router,
};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::api::{self, AppState};
use crate::index::Index;
use crate::reconcile::Reconciler;

pub fn rad_home() -> PathBuf {
    std::env::var_os("RAD_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/radicle"))
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("HUB_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/data"))
}

fn web_root() -> PathBuf {
    std::env::var_os("HUB_WEB_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/app/web"))
}

static HTTP_REQUESTS: AtomicU64 = AtomicU64::new(0);

async fn security_headers_mw(req: Request<Body>, next: middleware::Next) -> axum::response::Response {
    HTTP_REQUESTS.fetch_add(1, Ordering::Relaxed);
    let mut resp = next.run(req).await;
    api::security_headers(resp.headers_mut());
    resp
}

pub async fn run() -> Result<()> {
    let home = rad_home();
    let data = data_dir();
    let config_rid = std::env::var("HUB_CONFIG_RID").context("HUB_CONFIG_RID not set")?;
    let hub_did = {
        let out = std::process::Command::new("rad")
            .args(["self", "--nid"])
            .env("RAD_HOME", &home)
            .env("RAD_PASSPHRASE", "")
            .output()
            .context("failed to run `rad self --nid`")?;
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    let index = Arc::new(Index::open(&data.join("index.db"))?);
    let reconciler = Arc::new(Reconciler::new(home.clone(), config_rid, hub_did, index.clone()));
    let state = AppState { home: home.clone(), index, reconciler: reconciler.clone() };
    let rec = reconciler.clone();
    tokio::spawn(async move { rec.run(Duration::from_secs(5)).await });

    let state2 = state.clone();
    let app = Router::new()
        .merge(api::router(state.clone()))
        .merge(crate::auth::router().with_state(state.clone()))
        .merge(crate::registry_auth::router().with_state(state.clone()))
        .nest("/api/hub/v1/admin", {
            let st = state2.clone();
            axum::Router::new()
                .route("/status", get({
                    let st = st.clone();
                    move |headers: HeaderMap| {
                        let st = st.clone();
                        async move { crate::api::admin_status(axum::extract::State(st), headers).await }
                    }
                }))
                .route_layer(middleware::from_fn_with_state(state2.clone(), crate::auth::require_admin))
        })
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", {
            let st = reconciler.state.clone();
            get(move || {
                let st = st.clone();
                async move {
                    match st.read().unwrap().as_ref() {
                        Some(_) => axum::response::Response::new(axum::body::Body::from("ready")),
                        None => axum::http::Response::builder()
                            .status(503)
                            .body(axum::body::Body::from("config not loaded"))
                            .unwrap(),
                    }
                }
            })
        })
        // git smart-HTTP (/…​.git/…) or web UI (static files, SPA fallback to 200.html)
        .fallback(move |req: Request<Body>| {
            let state = state2.clone();
            let web = web_root();
            async move {
                let path = req.uri().path().to_string();
                if path.contains(".git/") {
                    let method = req.method().clone();
                    let qs = axum::extract::RawQuery(req.uri().query().map(|q| q.to_string()));
                    let headers = req.headers().clone();
                    let body = axum::body::to_bytes(req.into_body(), usize::MAX).await.unwrap_or_default();
                    return crate::githttp::handle(
                        axum::extract::State(state),
                        method,
                        axum::extract::Path(path),
                        qs,
                        headers,
                        Body::from(body),
                    )
                    .await;
                }
                let resp = ServeDir::new(&web).oneshot(req).await.unwrap().map(Body::new);
                if resp.status() == axum::http::StatusCode::NOT_FOUND {
                    let req = Request::builder().uri("/200.html").body(Body::empty()).unwrap();
                    return ServeFile::new(web.join("200.html")).oneshot(req).await.unwrap().map(Body::new);
                }
                resp
            }
        })
        .layer(middleware::from_fn(security_headers_mw));

    // optional metrics listener (off by default, never routed by the proxy)
    if let Ok(mlisten) = std::env::var("HUB_METRICS_LISTEN") {
        let maddr: SocketAddr = mlisten.parse().context("invalid HUB_METRICS_LISTEN")?;
        let mapp = Router::new().route("/metrics", get(|| async move {
            format!(
                "# HELP hub_http_requests_total Total HTTP requests\n# TYPE hub_http_requests_total counter\nhub_http_requests_total {}\n",
                HTTP_REQUESTS.load(Ordering::Relaxed)
            )
        }));
        tokio::spawn(async move {
            let l = tokio::net::TcpListener::bind(maddr).await.unwrap();
            axum::serve(l, mapp).await.unwrap();
        });
    }

    let listen = std::env::var("HUB_LISTEN").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
    let addr: SocketAddr = listen.parse().context("invalid HUB_LISTEN")?;
    eprintln!("[hub] listening on {addr}, data at {}", data.display());
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
