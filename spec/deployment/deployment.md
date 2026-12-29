# Deployment

↑ [Index](../index.md)

A hub is one `docker-compose.yaml` plus a `.env` file. The only state worth backing up is the **node key**, because it is the hub's identity. Everything else comes back from the Radicle network.

## Topology

Edges are labelled with the compose network they use. Dotted edges are shared volumes.

```mermaid
flowchart LR
    inet((Internet))
    proxy[proxy<br/>:80 :443]
    hub[hub<br/>:8080 web/API<br/>:8081 job API<br/>:8082 runner API]
    node[radicle-node<br/>:8776]
    broker[ci-broker]
    runner[ci-runner]
    sandbox[ci-sandbox<br/>+ job containers]
    gw[job-gateway]

    inet -- 443 --> proxy
    proxy -- edge --> hub
    inet <-- "p2p :8776" --> node
    hub -. radicle-home .- node
    broker -. radicle-home .- node
    broker -- ci-control --> hub
    runner -- "ci-control (via job-gateway)" --> gw
    runner -- "ci-docker :2376" --> sandbox
    sandbox -- ci-jobs --> gw
    gw -- "ci-control → :8081 / :8082" --> hub
    egress[egress-proxy]
    sandbox -- "ci-jobs (internal)" --> egress
    egress -- egress --> inet
```

Storage is shared through volumes, not networks: `hub` and `ci-broker` reach `radicle-node` through its control socket in the `radicle-home` volume.

## Services

| Service | Profile | Image | Volumes | Networks |
|---------|---------|-------|---------|----------|
| `proxy` | default | `caddy:2` | `caddy-data` | edge |
| `radicle-node` | default | built: `images/radicle-node` (release archive from `files.radicle.dev`, version and per-arch SHA-256 pinned in the Dockerfile) | `radicle-home` | p2p |
| `hub` | default | built: `images/hub` | `radicle-home`, `hub-data` | edge, ci-control |
| `registry` | default | `registry:2` (pinned digest) behind a small auth wrapper | `registry-data` | edge — serves `/v2/*` ([Registry](../architecture/registry.md), v1) |
| `ci-broker` | `ci` | built: `images/ci-broker` (radicle-ci-broker + hub-ci-adapter) | `radicle-home` | ci-control |
| `ci-runner` | `ci` | `code.forgejo.org/forgejo/runner` (pinned) | `runner-data` (state, cache) | ci-control, ci-docker |
| `ci-sandbox` | `ci` | built: `images/ci-sandbox` (docker:dind, `runtime: runsc`) | tmpfs | ci-docker, ci-jobs |
| `egress-proxy` | `ci` | built: `images/egress-proxy` (smokescreen, pinned tag) | – | ci-jobs, egress |
| `job-gateway` | `ci` | `caddy:2` (single CI entry point: runner API and action proxy → `hub:8082`, cache → runner, job API → `hub:8081`) | – | ci-control, ci-jobs |

## Volumes

| Volume | Content | Back up? |
|--------|---------|----------|
| `radicle-home` | node key, Radicle storage | **key only** (`keys/`); storage is re-fetched ([Operations](operations.md#backup-and-restore)) |
| `hub-data` | SQLite index, sessions, CI logs, artifacts, action mirrors | no |
| `registry-data` | OCI image blobs and manifests (v1; rebuildable from CI) | no |
| `caddy-data` | TLS certificates | no |
| `runner-data` | runner state, CI caches | no |

## Host requirements

| Requirement | Needed for |
|-------------|------------|
| Linux x86_64 or arm64, Docker Engine ≥ 24 with Compose v2 | everything |
| Public TCP 443 (+80 for ACME) and 8776 | web, P2P |
| ≥ 2 vCPU / 4 GB RAM; with CI ≥ 6 vCPU / 12 GB RAM (the sandbox keeps its image cache in RAM: measured 4.4 GiB peak during a Rust release build with four images cached; raise the sandbox `mem_limit` for heavier builds) | – |
| **gVisor** (`runsc`, from gVisor's apt repository) registered in Docker's `daemon.json` with `--net-raw --allow-packet-socket-write` | `ci` profile **from v2**; v1 runs the sandbox as plain `docker:dind` ([Releases](../goals.md#releases)) |

From v2, without gVisor, run without the `ci` profile and register a [remote runner](../ci/ci-security.md#isolation-layers).

## Detail notes

- [docker-compose.yaml](docker-compose.md): the full file, with comments.
- [Fallback hub](fallback-hub.md) (v3): bringing up a second hub from the network.
- [Operations](operations.md): backup and restore, upgrades, health and metrics, retention, admin CLI.

## Commands

```sh
cp .env.example .env                    # set HUB_DOMAIN, HUB_CONFIG_RID
docker compose run --rm hub init        # first hub only: create node key + private config repo, print DID
# add the printed hub DID to the config repo's allow list (rad id update --allow <hub-did>),
# commit + push the config repo, then from any machine holding it:
rad node connect <hub-did>            # one-time bring-up: lets the hub fetch the private config repo
docker compose --profile ci up -d
docker compose exec hub hub runner add local   # print runner UUID + token for runner.yaml
```
