//! Thin read-only access to Radicle storage via `git` (bare repos under
//! `RAD_HOME/storage/<rid-hex>`). v1 interim: later phases may switch to the
//! `radicle` crate directly (D3); the storage layout is the same.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn repo_dir(home: &Path, rid: &str) -> PathBuf {
    home.join("storage").join(rid.trim_start_matches("rad:"))
}

/// Current head of the canonical branch, if the repo is stored locally.
pub fn head(home: &Path, rid: &str) -> Result<Option<String>> {
    let dir = repo_dir(home, rid);
    if !dir.exists() {
        return Ok(None);
    }
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(&dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .context("failed to run git")?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_string()))
}

/// Read a file at the repo's HEAD from local storage.
pub fn read_file_at_head(home: &Path, rid: &str, path: &str) -> Result<Option<String>> {
    let dir = repo_dir(home, rid);
    if !dir.exists() {
        return Ok(None);
    }
    let spec = format!("HEAD:{path}");
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(&dir)
        .args(["cat-file", "-p", &spec])
        .output()
        .context("failed to run git")?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&out.stdout).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_repo() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("rad_home");
        let rid_hex = "z368QBcXrRhxpTQs9g29xfw3AnpPY";
        let bare = home.join("storage").join(rid_hex);
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        let run = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .output()
                .unwrap();
            assert!(out.status.success(), "git {:?}: {:?}", args, out.stderr);
        };
        run(&["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
        std::fs::write(wt.join("hub.yaml"), "version: 1\n").unwrap();
        run(&["--git-dir", bare.to_str().unwrap(), "--work-tree", wt.to_str().unwrap(), "add", "hub.yaml"]);
        run(&["--git-dir", bare.to_str().unwrap(), "--work-tree", wt.to_str().unwrap(), "commit", "-q", "-m", "init"]);
        (tmp, home)
    }

    #[test]
    fn reads_file_at_head() {
        let (_tmp, home) = fixture_repo();
        let rid = "rad:z368QBcXrRhxpTQs9g29xfw3AnpPY";
        assert_eq!(
            read_file_at_head(&home, rid, "hub.yaml").unwrap(),
            Some("version: 1\n".to_string())
        );
        assert!(read_file_at_head(&home, rid, "nope.yaml").unwrap().is_none());
        assert!(head(&home, rid).unwrap().is_some());
        assert!(head(&home, "rad:zMissing").unwrap().is_none());
    }
}
