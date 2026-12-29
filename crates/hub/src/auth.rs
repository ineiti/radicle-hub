//! v1 login: admin-only, rad/node IDs from the config repo.
//!
//! Flow (spec/identity/login.md#v1-login): the hub issues a challenge; the
//! user signs it with their node key using existing ssh tooling (ssh-agent,
//! see scripts/sign-challenge.py) — no rad-hub CLI. The hub verifies the raw
//! Ed25519 signature against the did:key public key and checks the DID
//! against `admins` in hub.yaml. On success: `__Host-session` cookie,
//! node→session binding stored hub-local in the index.

use anyhow::{anyhow, bail, Result};
use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use anyhow::Context as _;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use rand::RngCore;
use sha2::Digest as _;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::api::AppState;

pub const SESSION_COOKIE: &str = "__Host-session";
const CHALLENGE_TTL_SECS: u64 = 300;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/hub/v1/auth/challenge", post(challenge))
        .route("/api/hub/v1/auth/login", post(login))
        .route("/api/hub/v1/auth/whoami", get(whoami))
}

/// Decode a did:key (multibase base58btc, multicodec ed25519-pub) to the raw key.
pub fn did_to_pubkey(did: &str) -> Result<VerifyingKey> {
    let b58 = did.strip_prefix('z').ok_or_else(|| anyhow!("not a did:key"))?;
    let bytes = bs58::decode(b58).into_vec()?;
    // multicodec ed25519-pub: 0xed 0x01 + 32 bytes
    if bytes.len() != 34 || bytes[0] != 0xed || bytes[1] != 0x01 {
        bail!("not an ed25519 did:key");
    }
    VerifyingKey::from_bytes(bytes[2..].try_into()?).map_err(|e| anyhow!(e))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn new_nonce() -> String {
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    hex(&b)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Deserialize)]
struct ChallengeReq {
    did: String,
}

#[derive(Serialize)]
struct ChallengeResp {
    nonce: String,
    message: String,
    expires: u64,
}

async fn challenge(State(state): State<AppState>, Json(req): Json<ChallengeReq>) -> Response {
    if did_to_pubkey(&req.did).is_err() {
        return (StatusCode::BAD_REQUEST, "invalid did").into_response();
    }
    let nonce = new_nonce();
    let expires = now() + CHALLENGE_TTL_SECS;
    let origin = std::env::var("HUB_DOMAIN").unwrap_or_else(|_| "localhost".into());
    let message = format!("radicle-hub login\n{}\n{nonce}\nhttps://{origin}\n{expires}", req.did);
    if let Err(e) = state.index.store_challenge(&nonce, &req.did, expires) {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")).into_response();
    }
    Json(ChallengeResp { nonce: nonce.clone(), message, expires }).into_response()
}

#[derive(Deserialize)]
struct LoginReq {
    did: String,
    nonce: String,
    /// base64 raw ed25519 signature over the challenge message
    signature: String,
}

async fn login(State(state): State<AppState>, headers: HeaderMap, Json(req): Json<LoginReq>) -> Response {
    let Some((challenge_did, expires)) = state.index.take_challenge(&req.nonce).ok().flatten() else {
        return (StatusCode::BAD_REQUEST, "unknown or used nonce").into_response();
    };
    if now() > expires {
        return (StatusCode::BAD_REQUEST, "challenge expired").into_response();
    }
    if challenge_did != req.did {
        return (StatusCode::BAD_REQUEST, "nonce bound to another DID").into_response();
    }
    let origin = std::env::var("HUB_DOMAIN").unwrap_or_else(|_| "localhost".into());
    let message = format!("radicle-hub login\n{}\n{}\nhttps://{origin}\n{expires}", req.did, req.nonce);
    let pk = match did_to_pubkey(&req.did) {
        Ok(p) => p,
        Err(_) => return (StatusCode::BAD_REQUEST, "invalid did").into_response(),
    };
    if verify_signature(&pk, message.as_bytes(), &req.signature).is_err() {
        return (StatusCode::UNAUTHORIZED, "signature verification failed").into_response();
    }
    // admission: only IDs listed in the config repo (v1: node DIDs in `admins`)
    let allowed = state
        .reconciler
        .state
        .read()
        .unwrap()
        .as_ref()
        .map(|s| s.config.admins.contains(&req.did))
        .unwrap_or(false);
    if !allowed {
        return (StatusCode::FORBIDDEN, "DID not in the config repo's admin list").into_response();
    }
    let mut sid = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut sid);
    let sid = hex(&sid);
    if let Err(e) = state.index.store_session(&sid, &req.did) {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")).into_response();
    }
    let mut headers = HeaderMap::new();
    headers.insert(
        header::SET_COOKIE,
        format!("{SESSION_COOKIE}={sid}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=43200").parse().unwrap(),
    );
    (headers, Json(serde_json::json!({ "did": req.did }))).into_response()
}

/// Resolve the session cookie to a DID (hub-local binding).
pub fn session_did(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    let jar = cookie_parse(cookies);
    let sid = jar.get(SESSION_COOKIE)?;
    state.index.session_did(sid).ok().flatten()
}

fn cookie_parse(cookies: &str) -> std::collections::HashMap<&str, &str> {
    cookies
        .split(';')
        .filter_map(|c| c.trim().split_once('='))
        .collect()
}

async fn whoami(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match session_did(&state, &headers) {
        Some(did) => Json(serde_json::json!({ "did": did })).into_response(),
        None => (StatusCode::UNAUTHORIZED, "not logged in").into_response(),
    }
}

/// Admin guard for /api/hub/v1/admin/*: valid session + DID in config admins.
pub async fn require_admin(
    State(state): State<AppState>,
    headers: HeaderMap,
    req: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> Response {
    let ok = session_did(&state, &headers)
        .map(|did| {
            state
                .reconciler
                .state
                .read()
                .unwrap()
                .as_ref()
                .map(|s| s.config.admins.contains(&did))
                .unwrap_or(false)
        })
        .unwrap_or(false);
    if ok {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, "admin login required").into_response()
    }
}

/// Verify a login signature: either raw base64 Ed25519 (ssh-agent via
/// scripts/sign-challenge.py) or an armored SSHSIG blob (`ssh-keygen -Y sign`).
fn verify_signature(pk: &VerifyingKey, message: &[u8], signature: &str) -> Result<()> {
    if signature.contains("SSH SIGNATURE") {
        verify_sshsig(pk, message, signature)
    } else {
        let sig_bytes = base64::engine::general_purpose::STANDARD
            .decode(signature.trim())
            .context("bad signature encoding")?;
        let sig = Signature::from_slice(&sig_bytes).context("bad signature")?;
        pk.verify(message, &sig).context("verification failed")
    }
}

/// Parse PROTOCOL.sshsig: MAGIC || string namespace || string hashalg ||
/// string reserved || string sigblob, where sigblob = string alg || string sig,
/// and sig is over MAGIC || namespace || hashalg || reserved || string H(msg).
fn verify_sshsig(pk: &VerifyingKey, message: &[u8], armor: &str) -> Result<()> {
    use sha2::Digest;
    let b64 = armor
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect::<String>();
    let blob = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .context("bad sshsig armor")?;
    let mut cur = &blob[..];
    let magic = take(&mut cur, 6)?;
    if magic != b"SSHSIG" {
        bail!("not an SSHSIG blob");
    }
    let version = take(&mut cur, 4)?;
    if version != [0, 0, 0, 1] {
        bail!("unsupported sshsig version");
    }
    let _pubkey_blob = take_str(&mut cur)?; // signer's public key; we verify against the DID instead
    let namespace = take_str(&mut cur)?;
    let reserved = take_str(&mut cur)?;
    let hashalg = take_str(&mut cur)?;
    let sigblob = take_str(&mut cur)?;
    let h: Vec<u8> = match hashalg {
        b"sha256" => sha2::Sha256::digest(message).to_vec(),
        b"sha512" => sha2::Sha512::digest(message).to_vec(),
        other => bail!("unsupported sshsig hash {}", String::from_utf8_lossy(other)),
    };
    // signed prelude (verified against ssh-keygen -Y sign output): MAGIC || ns || reserved || hashalg || H
    let mut prelude = Vec::new();
    prelude.extend_from_slice(b"SSHSIG");
    put_str(&mut prelude, namespace);
    put_str(&mut prelude, reserved);
    put_str(&mut prelude, hashalg);
    put_str(&mut prelude, &h);
    let mut scur = sigblob;
    let alg = take_str(&mut scur)?;
    if alg != b"ssh-ed25519" {
        bail!("unsupported sig alg {}", String::from_utf8_lossy(alg));
    }
    let sig = take_str(&mut scur)?;
    let sig = Signature::from_slice(sig).context("bad sshsig sig")?;
    pk.verify(&prelude, &sig).context("sshsig verification failed")
}

fn take<'a>(cur: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    if cur.len() < n {
        bail!("short sshsig blob");
    }
    let (a, b) = cur.split_at(n);
    *cur = b;
    Ok(a)
}

fn take_str<'a>(cur: &mut &'a [u8]) -> Result<&'a [u8]> {
    if cur.len() < 4 {
        bail!("short sshsig blob");
    }
    let n = u32::from_be_bytes([cur[0], cur[1], cur[2], cur[3]]) as usize;
    take(cur, 4).map(|_| ())?;
    take(cur, n)
}

fn put_str(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u32).to_be_bytes());
    out.extend_from_slice(s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn did_roundtrip_and_verify() {
        let sk = SigningKey::generate(&mut rand::thread_rng());
        let pk = sk.verifying_key();
        let mut mc = vec![0xed, 0x01];
        mc.extend_from_slice(pk.as_bytes());
        let did = format!("z{}", bs58::encode(&mc).into_string());
        let decoded = did_to_pubkey(&did).unwrap();
        assert_eq!(decoded.as_bytes(), pk.as_bytes());
        let msg = b"radicle-hub login\n...";
        let sig = sk.sign(msg);
        assert!(decoded.verify(msg, &sig).is_ok());
        assert!(decoded.verify(b"other", &sig).is_err());
    }

    #[test]
    fn rejects_garbage_did() {
        assert!(did_to_pubkey("z123").is_err());
        assert!(did_to_pubkey("notsupported").is_err());
    }

    #[test]
    fn sshsig_roundtrip() {
        use ed25519_dalek::Signer;
        use sha2::Digest;
        let sk = SigningKey::generate(&mut rand::thread_rng());
        let pk = sk.verifying_key();
        let msg = b"radicle-hub login\nz6MkTest\nnonce\nhttps://h\n123";
        // build an SSHSIG blob like ssh-keygen -Y sign -n radicle-hub-login would
        let h = sha2::Sha256::digest(msg);
        let mut prelude = Vec::new();
        prelude.extend_from_slice(b"SSHSIG");
        put_str(&mut prelude, b"radicle-hub-login");
        put_str(&mut prelude, b"");
        put_str(&mut prelude, b"sha256");
        put_str(&mut prelude, &h);
        let sig = sk.sign(&prelude);
        let mut sigblob = Vec::new();
        put_str(&mut sigblob, b"ssh-ed25519");
        put_str(&mut sigblob, sig.to_bytes().as_slice());
        // file format: MAGIC || uint32 version || string pubkey || string namespace
        //              || string hashalg || string reserved || string sigblob
        let mut pubkey_blob = Vec::new();
        put_str(&mut pubkey_blob, b"ssh-ed25519");
        put_str(&mut pubkey_blob, pk.as_bytes());
        let mut blob = Vec::new();
        blob.extend_from_slice(b"SSHSIG");
        blob.extend_from_slice(&1u32.to_be_bytes());
        put_str(&mut blob, &pubkey_blob);
        put_str(&mut blob, b"radicle-hub-login");
        put_str(&mut blob, b"");
        put_str(&mut blob, b"sha256");
        put_str(&mut blob, &sigblob);
        let armor = format!(
            "-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n",
            base64::engine::general_purpose::STANDARD.encode(&blob)
        );
        verify_sshsig(&pk, msg, &armor).unwrap();
        // wrong message must fail
        assert!(verify_sshsig(&pk, b"other", &armor).is_err());
    }
}

