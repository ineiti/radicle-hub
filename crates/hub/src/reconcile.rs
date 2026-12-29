//! Reconciler: watch the config repo's canonical branch, validate hub.yaml,
//! apply it (seeding + index). Idempotent; rejects and keeps the last good
//! config on error. Spec: spec/architecture/hub-yaml.md#reconciler-behaviour.
//!
//! v1 note: ref/COB signature rules are enforced by radicle-node on fetch, so
//! locally stored refs can be trusted; hub.yaml is validated against the JSON
//! schema and the hub DID check in config.rs.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use crate::config::{self, HubYaml};
use crate::git;
use crate::index::{Index, RepoRow};

pub struct State {
    pub config: HubYaml,
    pub config_head: String,
}

pub struct Reconciler {
    home: PathBuf,
    config_rid: String,
    pub hub_did: String,
    index: Arc<Index>,
    pub state: Arc<RwLock<Option<State>>>,
}

fn rad(home: &Path, args: &[&str]) -> Result<()> {
    let out = Command::new("rad")
        .args(args)
        .env("RAD_HOME", home)
        .env("RAD_PASSPHRASE", "")
        .output()
        .context("failed to run `rad`")?;
    if !out.status.success() {
        anyhow::bail!("`rad {}` failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr));
    }
    Ok(())
}

impl Reconciler {
    pub fn new(home: PathBuf, config_rid: String, hub_did: String, index: Arc<Index>) -> Self {
        Reconciler { home, config_rid, hub_did, index, state: Arc::new(RwLock::new(None)) }
    }

    /// Seed a repo with scope `all` (web-authored namespaces replicate).
    fn seed(&self, rid: &str) -> Result<()> {
        rad(&self.home, &["seed", rid, "--scope", "all"])?;
        Ok(())
    }

    /// One reconcile pass. Returns Ok(true) if the config changed and was applied.
    pub fn tick(&self) -> Result<bool> {
        let head = match git::head(&self.home, &self.config_rid)? {
            Some(h) => h,
            None => return Ok(false), // config repo not fetched yet
        };
        if self
            .index
            .get_meta("config_head")?
            .as_deref()
            == Some(head.as_str())
        {
            // index already at this head: make sure in-memory state is loaded
            // (e.g. right after startup)
            if self.state.read().unwrap().is_none() {
                if let Ok(cfg) = config::load(&self.home, &self.config_rid, &self.hub_did) {
                    if let Err(e) = crate::secrets::sync(&self.home, &self.config_rid, &cfg, &crate::serve::data_dir()) {
                        eprintln!("[reconciler] secrets sync failed: {e:#}");
                    }
                    *self.state.write().unwrap() =
                        Some(State { config: cfg, config_head: head });
                }
            }
            return Ok(false);
        }
        let cfg = config::load(&self.home, &self.config_rid, &self.hub_did)
            .context("invalid hub.yaml; keeping last good config")?;

        // apply: seed config repo + all listed repos, upsert the index
        self.seed(&self.config_rid)?;
        let mut rows = Vec::new();
        for r in &cfg.repos {
            if r.visibility != "public" {
                continue; // v1: only public project repos are served
            }
            self.seed(&r.rid)?;
            rows.push(RepoRow {
                alias: r.alias.clone(),
                rid: r.rid.clone(),
                visibility: r.visibility.clone(),
                ci_enabled: r.ci.enabled,
                head: git::head(&self.home, &r.rid)?,
            });
        }
        self.index.replace_repos(&rows)?;
        self.index.set_meta("config_head", &head)?;
        // decrypt SOPS secrets from the config repo into HUB_DATA (phase 6)
        if let Err(e) = crate::secrets::sync(&self.home, &self.config_rid, &cfg, &crate::serve::data_dir()) {
            eprintln!("[reconciler] secrets sync failed: {e:#}");
        }
        *self.state.write().unwrap() = Some(State { config: cfg, config_head: head });
        Ok(true)
    }

    pub async fn run(self: Arc<Self>, interval: Duration) {
        loop {
            match self.tick() {
                Ok(true) => eprintln!("[reconciler] applied new config"),
                Ok(false) => {}
                Err(e) => eprintln!("[reconciler] error (keeping last good config): {e:#}"),
            }
            tokio::time::sleep(interval).await;
        }
    }
}
