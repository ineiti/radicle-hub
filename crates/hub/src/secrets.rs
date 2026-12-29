//! CI secrets (v1): SOPS/age files in the config repo, decrypted by the hub
//! (spec/ci/secrets.md). The hub's age identity is derived from its Radicle node
//! key (ssh-to-age -private-key); decrypted values land in HUB_DATA/secrets.json
//! (mode 0600, shared volume) for the engine to inject into tasks. The engine
//! masks secret values in logs.

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::HubYaml;
use crate::git;

fn run(cmd: &mut Command) -> Result<String> {
    let out = cmd.output()?;
    if !out.status.success() {
        anyhow::bail!("{}: {}", cmd.get_program().to_string_lossy(), String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Derive the hub's age identity from its Radicle node key.
pub fn age_identity(home: &Path) -> Result<String> {
    let key = home.join("keys").join("radicle");
    let mut cmd = Command::new("ssh-to-age");
    cmd.arg("-private-key").arg("-i").arg(&key);
    run(&mut cmd).map(|s| s.trim().to_string())
}

/// Decrypt one SOPS file from the config repo at HEAD into a map.
fn decrypt_file(home: &Path, config_rid: &str, age_key: &str, path: &str) -> Result<Option<BTreeMap<String, String>>> {
    let Some(text) = git::read_file_at_head(home, config_rid, path)? else {
        return Ok(None);
    };
    let tmp = std::env::temp_dir().join(format!("sops-{}-{}", std::process::id(), path.replace('/', "_")));
    std::fs::write(&tmp, text)?;
    let mut cmd = Command::new("sops");
    cmd.arg("-d").arg(&tmp)
        .env("SOPS_AGE_KEY", age_key);
    let out = cmd.output()?;
    let _ = std::fs::remove_file(&tmp);
    if !out.status.success() {
        // undecryptable (e.g. hub not a recipient): skip with a warning
        eprintln!("[secrets] cannot decrypt {path}: {}", String::from_utf8_lossy(&out.stderr).trim());
        return Ok(None);
    }
    let v: serde_yaml::Value = serde_yaml::from_slice(&out.stdout)?;
    let mut map = BTreeMap::new();
    if let serde_yaml::Value::Mapping(m) = v {
        for (k, val) in m {
            if k.as_str() == Some("sops") {
                continue; // SOPS metadata
            }
            if let (Some(k), Some(s)) = (k.as_str(), val.as_str()) {
                map.insert(k.to_string(), s.to_string());
            }
        }
    }
    Ok(Some(map))
}

/// Decrypt hub-wide + per-repo secrets into HUB_DATA/secrets.json.
pub fn sync(home: &Path, config_rid: &str, cfg: &HubYaml, data: &Path) -> Result<()> {
    let age_key = age_identity(home)?;
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    if let Some(hub) = decrypt_file(home, config_rid, &age_key, "secrets/hub.enc.yaml")? {
        out.insert("*".to_string(), hub);
    }
    for r in &cfg.repos {
        if !r.ci.enabled {
            continue;
        }
        let path = format!("secrets/{}.enc.yaml", r.alias.replace('/', "__"));
        if let Some(m) = decrypt_file(home, config_rid, &age_key, &path)? {
            out.insert(r.alias.clone(), m);
        }
    }
    let json = serde_json::to_string(&out)?;
    let target = data.join("secrets.json");
    std::fs::create_dir_all(data)?;
    // write 0600
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(&target, json)?;
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

pub fn load(data: &Path) -> BTreeMap<String, BTreeMap<String, String>> {
    let Ok(b) = std::fs::read(data.join("secrets.json")) else { return BTreeMap::new() };
    serde_json::from_slice(&b).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decrypted_yaml_shape() {
        // decrypt_file output shape: top-level map of string->string (sops metadata stripped)
        let y: serde_yaml::Value = serde_yaml::from_str("TOKEN: abc\nsops:\n  age: []\n").unwrap();
        let mut map = BTreeMap::new();
        if let serde_yaml::Value::Mapping(m) = y {
            for (k, v) in m {
                if k.as_str() == Some("sops") { continue; }
                if let (Some(k), Some(s)) = (k.as_str(), v.as_str()) {
                    map.insert(k.to_string(), s.to_string());
                }
            }
        }
        assert_eq!(map.get("TOKEN").map(|s| s.as_str()), Some("abc"));
    }
}
