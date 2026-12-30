//! `hub init`: create the node key and, unless `--no-config`, the private
//! config repo. Prints the hub DID, the age recipient (for SOPS in the
//! config repo) and the config repo RID.
//!
//! v1 shells out to the `rad` CLI shipped in the image (Heartwood release);
//! later phases replace this with direct `radicle` crate calls (D3).

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

fn rad_home() -> PathBuf {
    std::env::var_os("RAD_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/radicle"))
}

fn git_env(cmd: &mut Command) {
    cmd.env("GIT_AUTHOR_NAME", "radicle-hub")
        .env("GIT_AUTHOR_EMAIL", "hub@localhost")
        .env("GIT_COMMITTER_NAME", "radicle-hub")
        .env("GIT_COMMITTER_EMAIL", "hub@localhost");
}

fn rad(home: &Path, cwd: Option<&Path>, args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("rad");
    cmd.args(args)
        .env("RAD_HOME", home)
        .env("RAD_PASSPHRASE", "");
    git_env(&mut cmd);
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    let out = cmd
        .output()
        .context("failed to run `rad` (is the Heartwood release installed in the image?)")?;
    if !out.status.success() {
        anyhow::bail!(
            "`rad {}` failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn run(no_config: bool) -> Result<()> {
    let home = rad_home();
    std::fs::create_dir_all(&home).context("create RAD_HOME")?;

    // An empty keys/ dir (e.g. left behind by a failed `rad auth`) must not
    // skip auth: check for an actual key file, not just the directory.
    let has_key = std::fs::read_dir(home.join("keys"))
        .map(|mut entries| entries.any(|e| e.is_ok()))
        .unwrap_or(false);
    if !has_key {
        rad(&home, None, &["auth", "--alias", "hub"])?;
    }
    let did = rad(&home, None, &["self", "--nid"])?;
    println!("HUB DID: {did}");

    match age_recipient(&home) {
        Some(r) => println!("age recipient: {r}"),
        None => println!("age recipient: could not derive it from the public key"),
    }

    if !no_config {
        let rid = create_config_repo(&home, &did)?;
        println!("HUB_CONFIG_RID: {rid}");
        println!("next: add the hub DID to the config repo's allow list (rad id update --allow {did}),");
        println!("commit + push, then from any machine holding it: rad node connect {did}");
    }
    Ok(())
}

/// Derive the age recipient (for SOPS) from the hub's SSH ed25519 public key,
/// the same conversion `ssh-to-age` performs: ed25519 point → Montgomery
/// u-coordinate, bech32-encoded with HRP "age" (see the age file-key spec).
fn age_recipient(home: &Path) -> Option<String> {
    use base64::Engine;

    fn take_str<'a>(cur: &mut &'a [u8]) -> Option<&'a [u8]> {
        if cur.len() < 4 {
            return None;
        }
        let n = u32::from_be_bytes([cur[0], cur[1], cur[2], cur[3]]) as usize;
        let (len, rest) = cur.split_at(4);
        let _ = len;
        if rest.len() < n {
            return None;
        }
        let (s, rest) = rest.split_at(n);
        *cur = rest;
        Some(s)
    }

    let pub_path = std::fs::read_dir(home.join("keys"))
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "pub"))?;
    let line = std::fs::read_to_string(pub_path).ok()?;
    let encoded = line.split_whitespace().nth(1)?;
    let blob = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()?;
    // ssh-ed25519 public key blob: string "ssh-ed25519" || string <32-byte key>
    let mut cur: &[u8] = &blob;
    if take_str(&mut cur) != Some(b"ssh-ed25519") {
        return None;
    }
    let key: [u8; 32] = take_str(&mut cur)?.try_into().ok()?;
    let verifying = ed25519_dalek::VerifyingKey::from_bytes(&key).ok()?;
    let montgomery = verifying.to_montgomery();
    use bech32::ToBase32;
    bech32::encode(
        "age",
        montgomery.to_bytes().to_base32(),
        bech32::Variant::Bech32,
    )
    .ok()
}

fn create_config_repo(home: &Path, did: &str) -> Result<String> {
    let tmp = std::env::temp_dir().join(format!("hub-config-{}", std::process::id()));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    std::fs::create_dir_all(&tmp)?;

    let domain = std::env::var("HUB_DOMAIN").unwrap_or_else(|_| "hub.example.org".to_string());
    let hub_yaml = format!(
        r#"version: 1
hub:
  name: "Radicle Hub"
  url: "https://{domain}"
  hubs:
    - did: {did}
      role: main
admins: []        # person RIDs allowed to log in (v1 admission; see spec/architecture/hub-yaml.md)
repos: []         # alias, rid, visibility, ci
ci:
  runners:
    - name: local
      labels: [ubuntu-latest, docker]
"#
    );
    std::fs::write(tmp.join("hub.yaml"), hub_yaml)?;
    std::fs::write(
        tmp.join(".sops.yaml"),
        "creation_rules:\n  - age: []  # add recipients: hub node key + admins (see spec/ci/secrets.md)\n",
    )?;

    let git = |args: &[&str]| -> Result<()> {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(&tmp);
        git_env(&mut cmd);
        let out = cmd.output().context("failed to run `git`")?;
        if !out.status.success() {
            anyhow::bail!("`git {}` failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr));
        }
        Ok(())
    };
    git(&["init", "-q", "-b", "main"])?;
    git(&["add", "."])?;
    git(&["commit", "-q", "-m", "hub.yaml: initial config"])?;

    rad(
        home,
        Some(&tmp),
        &[
            "init",
            "--name",
            "hub-config",
            "--description",
            "Radicle Hub configuration",
            "--default-branch",
            "main",
            "--private",
            "--no-confirm",
        ],
    )?;
    let rid = rad(home, Some(&tmp), &["."])?;
    Ok(rid)
}

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_compiles() {
        assert_eq!(2 + 2, 4);
    }
}
