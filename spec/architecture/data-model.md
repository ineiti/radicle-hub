# Data model

↑ [Architecture](architecture.md)

## Where state lives

```mermaid
flowchart LR
    subgraph durable[Durable: Radicle storage, replicated]
        repos[Project repos<br/>git refs]
        native[Native COBs<br/>issues, patches, identities]
        custom[Custom COBs<br/>projects, CI runs, certs]
        config[Config repo<br/>hub.yaml, secrets/*.yaml]
        profiles[Profile repos<br/>one per person]
    end
    subgraph cache[Rebuildable: hub-data volume]
        idx[(SQLite index)]
        sess[(sessions)]
        logs[(CI logs, artifacts)]
    end
    subgraph rcache[Rebuildable: runner-data volume]
        ccache[(CI caches)]
    end
    repos & native & custom & config & profiles --> idx
```

| State | Stored in | Replicated | Loss impact |
|-------|-----------|------------|-------------|
| Code, branches, tags | project repo | yes | none (peers have it) |
| Issues, patches, reviews | native COBs (`xyz.radicle.issue`, `xyz.radicle.patch`) | yes | none |
| Project boards (v3) | custom COB `org.radiclehub.project` in the project repo (repo projects) or the config repo (hub projects) | yes | none |
| CI run summaries | custom COB `org.radiclehub.ci.run` in the project repo | yes | none |
| Device certificates (v3) | custom COB `org.radiclehub.cert` in each repo the device writes to | yes | none |
| Hub configuration, members | `hub.yaml` in the config repo | yes | none |
| CI secrets | SOPS files in the config repo | yes (encrypted) | none |
| Person profile, devices, vouches | profile repo (`profile.yaml`) | yes | none |
| Search/list index | SQLite in `hub-data` | no | rebuild with `hub reindex` |
| Web sessions, personal access tokens | SQLite in `hub-data` | no | users log in again and create new tokens |
| Full CI logs, artifacts | `hub-data` | no | old logs and artifacts are lost (the summary and log digest remain in the COB) |
| CI caches | `runner-data` (each runner's own cache server) | no | next runs are slower |

## Repos the hub knows

- **Config repo**: one per hub, identified by `HUB_CONFIG_RID`. Its delegates are the hub admins. Several hubs can share one config repo (main + fallback).
- **Project repos**: listed in [hub.yaml](hub-yaml.md), and seeded with scope `all`, so web-authored writes (device keys) replicate ([Web signing](../identity/web-signing.md)).
- **Profile repos**: one per person, fetched on demand when someone logs in or appears as an author. See [Identity](../identity/identity.md).

Schemas: [Collaborative objects](cobs.md).
