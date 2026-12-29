# Architecture

↑ [Index](../index.md)

The hub is a thin, stateless layer on top of a Radicle node. Durable state lives in Radicle storage, which the network replicates. Everything else is a rebuildable cache.

## Components

```mermaid
flowchart TB
    browser([Browser])
    cli([rad CLI / rad-hub CLI])
    peers[(Radicle peers & seeds)]

    subgraph host[docker compose]
        proxy[proxy<br/>Caddy, TLS]
        subgraph hubsvc[hub]
            web[web UI<br/>SvelteKit static]
            api[hub-api<br/>Rust / Axum]
            recon[reconciler]
            engine[actions engine<br/>runner protocol]
            gitd[git smart-HTTP<br/>read-only]
            idx[(index cache<br/>SQLite)]
        end
        node[radicle-node]
        store[(Radicle storage<br/>~/.radicle)]
        registry[registry<br/>OCI, /v2/*]
        broker[radicle-ci-broker<br/>+ hub-ci-adapter]
        runner[forgejo-runner<br/>stock]
        sandbox[ci-sandbox<br/>plain Docker in v1, gVisor from v2]
    end

    browser --> proxy --> web & api & gitd
    browser --> proxy --> registry
    cli -- challenge signing --> api
    node <--> peers
    node <--> store
    api <--> store
    api -- control socket --> node
    recon --> store
    broker -- node events --> node
    broker -- trigger --> engine
    runner -- poll tasks --> engine
    runner -- run job --> sandbox
    sandbox -- "checkout, artifacts<br/>(via job-gateway)" --> gitd
    sandbox -- "actions/cache<br/>(via job-gateway)" --> runner
    api --> idx
```

| Component | Responsibility | Built or reused |
|-----------|----------------|-----------------|
| `radicle-node` | P2P replication, gossip, storage | reused (Heartwood) |
| `hub-api` | JSON API, auth, COB reads/writes, index | **built** (Rust, `radicle` crates) |
| web UI | GitHub-like frontend | **built** (SvelteKit + TypeScript) |
| reconciler | applies [hub.yaml](hub-yaml.md): seeding policy, aliases, members, CI config | **built** (part of `hub`) |
| actions engine | parses workflows, applies trust policy, serves the Forgejo runner protocol | **built** (part of `hub`) |
| git smart-HTTP | read-only clone/fetch for CI checkouts and HTTPS users | **built** wrapper around `git http-backend` |
| `registry` | OCI image registry at `/v2/*`, blobs in a hub-local volume; pull public, push from CI only (v1) | reused (`registry:2`, pinned), wrapped with token auth |
| `radicle-ci-broker` | turns node events into CI triggers | reused |
| `hub-ci-adapter` | broker adapter that forwards to the actions engine | **built** (small) |
| `forgejo-runner` | executes GitHub-Actions-syntax jobs | reused, unmodified |
| `ci-sandbox` | isolated container daemon for jobs | reused (docker:dind; plain in v1, under gVisor from v2 — see [Releases](../goals.md#releases)) |
| `egress-proxy` | the jobs' only route to the internet | reused (smokescreen, built from a pinned tag) |
| proxy | TLS, routing | reused (Caddy) |

## Detail notes

- [Data model](data-model.md): which state lives where, and what can be rebuilt.
- [Collaborative objects](cobs.md): native and custom COB types and their schemas.
- [hub.yaml](hub-yaml.md): the config repo format.
- [API](api.md): the Hub API (v1) and the Gitea-compatible subset (v2).
- [Private repositories](private-repos.md): Radicle private repos and how the hub enforces them.
- [Web security](web-security.md): threats to the web UI and API, rendering, headers, abuse limits.
- [Docker registry](registry.md): the v1 OCI endpoint at `/v2/*`.

## Cross-cutting rules

- **No hub-only durable state.** If losing `hub-data` loses information beyond caches, sessions, CI logs and artifacts or the image registry volume, that is a bug.
- **The hub never holds user signing keys.** Web writes are signed in the browser ([Signing web writes](../identity/web-signing.md)); in v1 there are no browser writes — admin actions are signed locally with ssh tooling (see [Login flows](../identity/login.md)).
- **Development** uses devbox for toolchains and red/green TDD, and every component has a README with run instructions.
