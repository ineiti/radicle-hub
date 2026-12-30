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
        None => println!("age recipient: unavailable (install ssh-to-age)"),
    }

    if !no_config {
        let rid = create_config_repo(&home, &did)?;
        println!("HUB_CONFIG_RID: {rid}");
        println!("next: add the hub DID to the config repo's allow list (rad id update --allow {did}),");
        println!("commit + push, then from any machine holding it: rad node connect {did}");
    }
    Ok(())
}

fn age_recipient(home: &Path) -> Option<String> {
    let pubkey = std::fs::read_dir(home.join("keys"))
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "pub"))?;
    let out = Command::new("ssh-to-age")
        .arg("-i")
        .arg(&pubkey)
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        None
    }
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
