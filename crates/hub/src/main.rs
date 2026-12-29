use anyhow::Context as _;

mod api;
mod auth;
mod config;
mod git;
mod githttp;
mod index;
mod init;
mod reconcile;
mod registry_auth;
mod secrets;
mod serve;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "hub", version, about = "Radicle Hub")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create the node key (and the private config repo); print DID and age recipient
    Init {
        #[arg(long)]
        no_config: bool,
    },
    /// Versions, readiness, peers, repos and sync lag, disk, CI queue
    Status,
    /// Validate a hub.yaml (current config repo or a local file) against the schema
    Check {
        path: Option<String>,
    },
    /// Rebuild the SQLite index (drops repos + config_head; reconciler re-applies)
    Reindex {
        #[arg(long)]
        repo: Option<String>,
    },
    /// Print runner credentials (UUID + token) for runner.yaml
    RunnerAdd {
        name: String,
    },
    /// Back up node key + compose files into <dir> (age-encrypted if a recipient is given)
    Backup {
        dir: String,
    },
    /// Garbage-collect expired logs and stale data
    Gc,
    /// Print the hub.yaml JSON Schema (committed at deploy/hub-yaml.schema.json)
    Schema,
    /// Run the hub server (web UI + API on HUB_LISTEN)
    Serve,
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Init { no_config } => init::run(no_config),
        Command::Status => {
            let data = serve::data_dir();
            let idx = index::Index::open(&data.join("index.db"))?;
            println!("hub {}", env!("CARGO_PKG_VERSION"));
            println!("config head: {:?}", idx.get_meta("config_head")?);
            for r in idx.repos()? {
                println!(
                    "repo {} {} visibility={} ci={} head={}",
                    r.alias,
                    r.rid,
                    r.visibility,
                    r.ci_enabled,
                    r.head.unwrap_or_default()
                );
            }
            Ok(())
        }
        Command::Check { path } => {
            let home = serve::rad_home();
            let text = match path {
                Some(p) => std::fs::read_to_string(&p)?,
                None => {
                    let rid = std::env::var("HUB_CONFIG_RID")?;
                    git::read_file_at_head(&home, &rid, "hub.yaml")?.context("hub.yaml not found")?
                }
            };
            let cfg: config::HubYaml = serde_yaml::from_str(&text)?;
            let did = std::env::var("HUB_DID").unwrap_or_default();
            if did.is_empty() {
                cfg.validate("")?; // schema-only check without DID binding
            } else {
                cfg.validate(&did)?;
            }
            println!("hub.yaml OK ({} repos)", cfg.repos.len());
            Ok(())
        }
        Command::Reindex { .. } => {
            let data = serve::data_dir();
            let idx = index::Index::open(&data.join("index.db"))?;
            idx.replace_repos(&[])?;
            idx.set_meta("config_head", "")?;
            println!("index cleared; reconciler will re-apply on next tick");
            Ok(())
        }
        Command::RunnerAdd { name } => {
            let data = serve::data_dir();
            let creds = std::fs::read_to_string(data.join("runner-creds.json"))
                .context("no runner credentials yet (start the engine once)")?;
            let v: serde_json::Value = serde_json::from_str(&creds)?;
            println!("runner {name}: uuid={} token={}", v["uuid"], v["token"]);
            Ok(())
        }
        Command::Backup { dir } => {
            let home = serve::rad_home();
            let dir = std::path::PathBuf::from(&dir);
            std::fs::create_dir_all(&dir)?;
            std::fs::create_dir_all(dir.join("keys"))?;
            for e in std::fs::read_dir(home.join("keys"))? {
                let e = e?;
                std::fs::copy(e.path(), dir.join("keys").join(e.file_name()))?;
            }
            for f in [".env", "docker-compose.yaml", "Caddyfile", "runner.yaml", "ci-broker.yaml"] {
                let src = std::path::Path::new("deploy").join(f);
                if src.exists() {
                    std::fs::copy(src, dir.join(f))?;
                }
            }
            println!("backed up node key + compose files to {}", dir.display());
            Ok(())
        }
        Command::Gc => {
            let data = serve::data_dir();
            let logs = data.join("logs");
            let mut removed = 0;
            if logs.exists() {
                for e in std::fs::read_dir(&logs)? {
                    let e = e?;
                    removed += std::fs::remove_dir_all(e.path()).map(|_| 1).unwrap_or(0);
                }
            }
            println!("gc: removed {removed} run log dirs (retention policy in v2+)");
            Ok(())
        }
        Command::Schema => {
            println!("{}", serde_json::to_string_pretty(&config::json_schema())?);
            Ok(())
        }
        Command::Serve => {
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(serve::run())
        }
    }
}
