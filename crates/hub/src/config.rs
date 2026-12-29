//! hub.yaml (v1 subset) — the config repo's `hub.yaml`.
//! Spec: spec/architecture/hub-yaml.md. In v1 only `hub`, `admins`,
//! `repos` and `ci` are used; teams/handles/identity/projects are v2/v3.

use anyhow::{bail, Context, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::git;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HubYaml {
    pub version: u32,
    pub hub: Hub,
    /// person RIDs allowed to log in (v1 admission)
    #[serde(default)]
    pub admins: Vec<String>,
    #[serde(default)]
    pub repos: Vec<RepoEntry>,
    #[serde(default)]
    pub ci: Ci,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Hub {
    pub name: String,
    pub url: String,
    pub hubs: Vec<HubNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HubNode {
    pub did: String,
    /// main | fallback
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepoEntry {
    /// URL path, e.g. `tools/radicle-hub`
    pub alias: String,
    pub rid: String,
    #[serde(default = "default_public")]
    pub visibility: String,
    #[serde(default)]
    pub ci: RepoCi,
}

fn default_public() -> String {
    "public".to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepoCi {
    #[serde(default)]
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ci {
    #[serde(default)]
    pub runners: Vec<Runner>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Runner {
    pub name: String,
    #[serde(default)]
    pub labels: Vec<String>,
}

impl HubYaml {
    pub fn validate(&self, hub_did: &str) -> Result<()> {
        if self.version != 1 {
            bail!("hub.yaml version must be 1, got {}", self.version);
        }
        if !self
            .hub
            .hubs
            .iter()
            .any(|h| h.did == hub_did && h.role == "main")
        {
            bail!("hub.yaml must list this hub's DID ({hub_did}) with role: main");
        }
        let mut aliases = std::collections::HashSet::new();
        for r in &self.repos {
            if !r
                .alias
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.' | '/'))
                || r.alias.starts_with('/')
                || r.alias.ends_with('/')
                || r.alias.contains("//")
            {
                bail!("invalid repo alias {:?}", r.alias);
            }
            if !aliases.insert(r.alias.clone()) {
                bail!("duplicate repo alias {:?}", r.alias);
            }
            if !r.rid.starts_with("rad:") {
                bail!("invalid rid {:?}", r.rid);
            }
            if r.visibility != "public" && r.visibility != "private" {
                bail!("invalid visibility {:?} (v1: only public repos are served)", r.visibility);
            }
        }
        Ok(())
    }
}

/// Load and validate hub.yaml from the config repo's HEAD in local storage.
pub fn load(home: &Path, config_rid: &str, hub_did: &str) -> Result<HubYaml> {
    let text = git::read_file_at_head(home, config_rid, "hub.yaml")?
        .context("hub.yaml not found at the config repo's HEAD")?;
    let cfg: HubYaml = serde_yaml::from_str(&text).context("hub.yaml does not match the v1 schema")?;
    cfg.validate(hub_did)?;
    Ok(cfg)
}

pub fn json_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(HubYaml)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DID: &str = "z6Mktest";

    fn sample() -> String {
        format!(
            r#"version: 1
hub:
  name: "Test"
  url: "https://hub.example.org"
  hubs:
    - did: {DID}
      role: main
admins: [rad:z3Alice]
repos:
  - alias: tools/demo
    rid: rad:z4Demo
ci:
  runners:
    - name: local
      labels: [ubuntu-latest]
"#
        )
    }

    #[test]
    fn parses_valid_v1() {
        let cfg: HubYaml = serde_yaml::from_str(&sample()).unwrap();
        cfg.validate(DID).unwrap();
        assert_eq!(cfg.repos[0].visibility, "public");
        assert!(!cfg.repos[0].ci.enabled);
    }

    #[test]
    fn rejects_wrong_version_and_unknown_fields() {
        let bad = sample().replace("version: 1", "version: 2");
        let cfg: HubYaml = serde_yaml::from_str(&bad).unwrap();
        assert!(cfg.validate(DID).is_err());
        let unknown = sample() + "teams: {}\n";
        assert!(serde_yaml::from_str::<HubYaml>(&unknown).is_err());
    }

    #[test]
    fn rejects_missing_hub_did_and_bad_alias() {
        let cfg: HubYaml = serde_yaml::from_str(&sample()).unwrap();
        assert!(cfg.validate("z6MkOther").is_err());
        let bad = sample().replace("alias: tools/demo", "alias: 'bad alias!'");
        let cfg: HubYaml = serde_yaml::from_str(&bad).unwrap();
        assert!(cfg.validate(DID).is_err());
    }

    #[test]
    fn committed_schema_is_up_to_date() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/hub-yaml.schema.json");
        let committed = std::fs::read_to_string(path).unwrap();
        assert_eq!(
            committed.trim(),
            serde_json::to_string_pretty(&json_schema()).unwrap().trim(),
            "deploy/hub-yaml.schema.json is stale: run `hub schema > deploy/hub-yaml.schema.json`"
        );
    }
}
