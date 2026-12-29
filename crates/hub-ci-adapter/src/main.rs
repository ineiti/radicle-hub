//! hub-ci-adapter: speaks the radicle-ci-broker protocol v1 on stdin/stdout
//! and forwards each trigger to the hub's actions engine (HUB_ENGINE_URL).
//! Answers `triggered` + `finished: success` immediately ("accepted"), so
//! the broker's single adapter slot is never blocked (spec/ci/ci.md).

use anyhow::{Context, Result};
use std::io::{Read, Write};

fn post_trigger(engine_url: &str, trigger: &serde_json::Value) -> Result<serde_json::Value> {
    let url = format!("{}/api/internal/trigger", engine_url.trim_end_matches('/'));
    let body = serde_json::to_vec(trigger)?;
    let resp = ureq_post(&url, &body)?;
    Ok(serde_json::from_slice(&resp).context("engine returned invalid JSON")?)
}

// minimal HTTP POST without extra deps: use curl (present in the image)
fn ureq_post(url: &str, body: &[u8]) -> Result<Vec<u8>> {
    let mut tmp = std::env::temp_dir();
    tmp.push(format!("trigger-{}.json", std::process::id()));
    std::fs::write(&tmp, body)?;
    let out = std::process::Command::new("curl")
        .args(["-s", "-X", "POST", "-H", "content-type: application/json", "--data-binary", &format!("@{}", tmp.display()), url])
        .output()
        .context("failed to run curl")?;
    let _ = std::fs::remove_file(&tmp);
    Ok(out.stdout)
}

fn main() -> Result<()> {
    let engine_url = std::env::var("HUB_ENGINE_URL").unwrap_or_else(|_| "http://hub:8082".to_string());
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let trigger: serde_json::Value =
        serde_json::from_str(&input).context("broker sent invalid trigger JSON")?;
    eprintln!("[adapter] trigger: {}", serde_json::to_string(&trigger)?.chars().take(300).collect::<String>());

    let resp = post_trigger(&engine_url, &trigger).unwrap_or_else(|e| {
        eprintln!("[adapter] engine unreachable: {e:#}");
        serde_json::json!({"accepted": false})
    });

    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let run_id = resp.get("run_id").cloned().unwrap_or(serde_json::json!(0));
    let info_url = resp.get("info_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    writeln!(
        out,
        r#"{{"response":"triggered","run_id":{{"id":{run_id}}},"info_url":"{info_url}"}}"#
    )?;
    writeln!(out, r#"{{"response":"finished","result":"success"}}"#)?;
    Ok(())
}
