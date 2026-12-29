# Fallback hub

↑ [Deployment](deployment.md)

**Version:** v3 (not in v1 — see [Releases](../goals.md#releases)).

A fallback hub serves the same config repo as the main hub. It has its own node key, and therefore its own DID.

## One-time preparation (while the main hub is up)

1. Create the fallback node key: `docker compose run --rm hub init --no-config` prints the DID and age recipient.
2. In the config repo, add it under `hub.hubs` with `role: fallback`. Add its age recipient to `.sops.yaml`, run `sops updatekeys`, then commit and `git push rad`.
3. Keep the fallback's `radicle-home/keys` backed up.

## Host choice

| Host | Web, issues, PRs, boards | CI |
|------|--------------------------|----|
| Linux server or VM with gVisor (x86_64 or arm64) | ✓ | ✓ (local sandbox) |
| macOS / Windows with Docker Desktop | ✓ | only with a remote runner. Docker Desktop's VM can't be given the runsc runtime; use a Linux VM (Lima, Colima, OrbStack machine) with gVisor for local CI |
| any host + remote runner registered | ✓ | ✓ |

## Bring-up

```mermaid
sequenceDiagram
    actor Admin
    participant B as Fallback hub B
    participant N as Radicle network
    participant DNS
    Admin->>B: docker compose --profile ci up -d (HUB_CONFIG_RID)
    B->>N: fetch config repo
    B->>B: reconciler: verify hub.yaml, B's DID listed?
    alt B listed
        B->>N: seed + fetch all repos in hub.yaml
        B->>B: reindex, decrypt secrets with own key
    else not listed
        B->>B: read-only mode, CI without secrets, banner
    end
    Admin->>DNS: optional: point hub.example.org to B
    Note over B: users log in (same DIDs), work continues
```

## Behaviour while serving

| Aspect | Behaviour |
|--------|-----------|
| URLs | identical paths (aliases and short IDs come from the config repo); only the host may differ |
| Issues, PRs, boards | read/write; COBs replicate back to A when A returns |
| Sessions | new; users log in again ([Login flows](../identity/login.md)) |
| CI history | all `ci.run` summaries visible; full logs only for runs B executed |
| CI duplicates | when A returns, both may run CI for the same commit; the UI groups runs by hub, and branch protection accepts either |
| Conflicts | none for COBs (operation-based merge); canonical branches follow Radicle's delegate/threshold rules |

## Shutdown

When A is back and has caught up (the admin page shows sync state per repo), stop B. Keep its volume for a quick restart, or discard it: nothing is lost.
