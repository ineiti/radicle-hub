# v1 execution plan

↑ [Index](index.md)

Scope: **v1** as defined in [Releases](goals.md#releases) — setup, admin login, code browsing, CI/CD, docker image registry, one `docker-compose.yaml`. Everything else (issues/patches UI, projects, handles, WoT, fallback hub, gVisor, multi-domain) is explicitly out.

Principles while executing:

- All durable state in Radicle; `hub-data` holds only caches, sessions, logs/artifacts and the registry volume ([Data model](architecture/data-model.md)).
- The hub never holds user signing keys ([Web security](architecture/web-security.md)).
- Red/green TDD per component ([Architecture](architecture/architecture.md)); every component gets a README with run instructions.
- Work top-down in the phases below; each task lists its spec anchor and its done-criterion. Check boxes as you go.

## Proposed repo layout

```
├── deploy/
│   ├── docker-compose.yaml      # the reference file from spec/deployment/docker-compose.md
│   ├── .env.example
│   ├── Caddyfile                # hub:8080 + handle /v2/* → registry:5000
│   └── runner.yaml
├── images/                      # Dockerfiles: radicle-node, hub, ci-broker, ci-sandbox, egress-proxy
├── crates/ (or src/)            # Rust workspace: hub (api+reconciler+engine), hub-ci-adapter
├── web/                         # SvelteKit static UI
├── spec/                        # this spec
└── spikes/                      # prior art, read-only reference
```

## Phase 0 — scaffolding

- [x] 0.1 Rust workspace (`crates/hub`, `crates/hub-ci-adapter`) + `web/` SvelteKit skeleton; `devbox run test` = `cargo test --workspace && npm --prefix web run check` (both green)
- [x] 0.2 `deploy/docker-compose.yaml` with `proxy`, `radicle-node`, `hub`, `registry` (default profile; CI services under `--profile ci`) + `deploy/.env.example`, `Caddyfile` (incl. `handle /v2/*`), `runner.yaml` — [docker-compose.yaml](deployment/docker-compose.md)
- [x] 0.3 `images/radicle-node/Dockerfile`: pinned Heartwood 1.11.0 musl archive per arch, SHA-256 verified (V9: `files.radicle.dev/releases/latest/`); `images/hub/Dockerfile` (rust + web build, ships `rad` for `hub init`)
- [x] 0.4 `hub init`: creates node key, prints DID + age recipient (ssh-to-age), creates the **private config repo** and prints its RID — verified with a throwaway `RAD_HOME` (`rad ls` shows `private`) — [Operations](deployment/operations.md#admin-cli)
- [x] 0.5 First-setup docs: [docs/setup.md](../docs/setup.md) — `rad id update --allow <hub-did>`, `rad node connect <hub-did>`, `docker compose up -d` — [Releases](goals.md#releases), [Private repositories](architecture/private-repos.md#the-config-repo)
- **Done when:** a fresh machine can run the compose file and the hub fetches the private config repo from the network. *(compose `up` on a real host still to be smoke-tested in phase 8)*

## Phase 1 — config repo + reconciler

- [x] 1.1 hub.yaml v1 schema: `hub`, `admins`, `repos` (alias, rid, visibility, ci), `ci`; JSON Schema via schemars, committed at `deploy/hub-yaml.schema.json` with a test keeping it in sync — [hub.yaml](architecture/hub-yaml.md)
- [x] 1.2 Reconciler (`crates/hub/src/reconcile.rs`): polls config repo HEAD, validates schema + hub-DID check, applies idempotently, keeps last good config on error (v1 trusts radicle-node ref validation) — [hub.yaml](architecture/hub-yaml.md#reconciler-behaviour)
- [x] 1.3 Seeding: `rad seed <rid> --scope all` for the config repo and every listed repo
- [x] 1.4 SQLite index (`crates/hub/src/index.rs`, in `HUB_DATA`): `repos` + `meta` tables; `hub status` prints them
- **Done when:** adding a repo to `hub.yaml` (signed commit) makes it appear seeded and indexed on the hub. *(verified locally: `hub init` → add repo to config → `hub serve` → `/readyz` 200, `hub status` lists the repo with head)*

## Phase 2 — Hub API v1 (reads) + git smart-HTTP

- [x] 2.1 Read endpoints: `GET /repos`, `/repos/{repo}`, `/branches`, `/tags`, `/commits`, `/tree/{ref}/{path}`, `/blob/{ref}/{path}`, `/raw/{ref}/{path}`, `/archive/{ref}.tar.gz` (`/compare` deferred) — [API](architecture/api.md#v1-hub-api); repo spec accepts alias, `rad:…`, `r/<rid>`
- [x] 2.2 Conventions: base `/api/hub/v1`, minimal OpenAPI at `/api/hub/v1/openapi.json` (full doc in later phases) — [API](architecture/api.md)
- [x] 2.3 git smart-HTTP read-only (`/<alias>.git`) via `git http-backend` (`crates/hub/src/githttp.rs`) — verified with `git clone http://…/demo.git`
- [x] 2.4 Security headers on all responses (CSP, nosniff, referrer-policy); `CSP: sandbox` + nosniff on `/raw` — [Web security](architecture/web-security.md)
- [x] Static web UI served from `HUB_WEB_ROOT` (fallback) — `/` returns the prerendered dashboard
- **Done when:** `rad clone`-equivalent HTTPS clone works and the API serves a repo tree/file/raw from the index+storage. *(verified locally against a throwaway RAD_HOME: repos/branches/commits/tree/raw/archive/openapi + clone + web `/` all 200)*

## Phase 3 — web UI v1 (read-only pages + admin)

- [x] 3.1 Shell: dashboard (repo list, prerendered `/`), repo pages: code tree/file/raw, commits — [Pages](ui/pages.md) v1 rows (blame/file finder deferred)
- [~] 3.2 Actions page: placeholder shell (`/<alias>/actions`); run list/detail/logs land with phase 5 — [Pages](ui/pages.md)
- [x] 3.3 Admin page (`/admin`): config head, hub DID, repo list via `GET /api/hub/v1/admin/status`; add/remove repo via signed `hub.yaml` commit (web login in phase 4) — [Pages](ui/pages.md), [Login flows](identity/login.md#v1-login)
- [~] 3.4 Dashboard `/` is prerendered and readable without JS; repo pages are SPA (fallback `200.html`) in this iteration — full no-JS prerender is a later refinement — [UI](ui/ui.md#principles)
- **Done when:** a public repo is browsable (code + commits) and CI runs render, all without login for public repos. *(verified: all v1 pages 200, API-driven; clone still OK)*

## Phase 4 — v1 login (admin-only)

- [x] 4.1 Challenge endpoint `POST /api/hub/v1/auth/challenge` + `POST /api/hub/v1/auth/login`: nonce bound to DID+origin+expiry; client signs with the node key via ssh-agent (`scripts/sign-challenge.py`), no rad-hub CLI; hub verifies the raw Ed25519 signature against the did:key and checks the DID against `admins` in hub.yaml — [Login flows](identity/login.md#v1-login)
- [x] 4.2 Session: `__Host-session` cookie (`HttpOnly; Secure; SameSite=Lax`, 12 h), node→session binding in the SQLite index (hub-local); `/api/hub/v1/auth/whoami`; admin guard on `/api/hub/v1/admin/*` — [Login flows](identity/login.md#session-rules), [Web security](architecture/web-security.md#sessions-csrf-and-tokens)
- [x] 4.3 Admin adds/removes IDs by signed commit to the config repo ("system login" = config-repo delegate) — [Decisions](decisions.md#decision-ledger) D36
- [x] `/login` page in the web UI (challenge → local signature → session)
- **Done when:** an allowed rad ID logs in via ssh-signed challenge and gets a session; a non-listed ID is refused. *(verified E2E: login 200 with cookie, admin 401→200, whoami OK; fixed startup bug where reconciler state wasn't loaded when index was already current)*

## Phase 5 — CI/CD v1

- [x] 5.1 `ci-broker` (0.32.1 pinned, V4) + `hub-ci-adapter` (Rust): node events → trigger JSON → `POST /api/internal/trigger` on the engine; answers `triggered`+`finished` immediately; broker filters DefaultBranch/PatchCreated/PatchUpdated; `update_job_cobs: true` in v1 (broker writes `xyz.radworks.job`) — [CI/CD](ci/ci.md)
- [x] 5.2 Actions engine (`engine/`, Go, based on spikes V5/V8): workflow discovery at the pushed sha, one job per workflow file, trust policy v1 (push auto; patch only if author ∈ `rad inspect --delegates`, else no run); no approval queue — [CI security](ci/ci-security.md#trust-policy)
- [x] 5.3 compose `--profile ci`: `engine` sidecar (:8081 job API + :8082 runner API), `ci-broker`, stock `forgejo-runner` one-job (V5/V6), `ci-sandbox` plain docker:dind (v1), `job-gateway`, `egress-proxy` (smokescreen pinned, V14); `docker compose --profile ci config` validates — [docker-compose.yaml](deployment/docker-compose.md)
- [x] 5.4 Job API: checkout via git smart-HTTP from Radicle storage (job token basic auth), artifacts v4 (Twirp + signed blob URLs, Forgejo forks substituted, V8), logs persisted to `HUB_DATA/logs/` — [Workflows](ci/workflows.md), [CI security](ci/ci-security.md#job-token)
- [~] 5.5 Run records: v1 keeps runs in `HUB_DATA/runs.json` (shared volume, hub serves them via `/api/hub/v1/repos/{alias}/actions/...`); broker writes `xyz.radworks.job` COBs. The `org.radiclehub.ci.run` COB (durable, in-repo) is deferred to the radicle-crate integration — [COBs](architecture/cobs.md)
- [x] 5.6 Action proxy `/_actions/*` with owner allowlist + artifact-action substitution — [Workflows](ci/workflows.md#action-resolution-uses)
- [x] Web UI: `/<alias>/actions` run list + `/<alias>/actions/<run>` job logs
- **Done when:** pushing a commit to a seeded repo runs its workflow end-to-end (log visible in the UI, artifacts downloadable); a non-delegate patch gets no run. *(verified E2E locally: node+adapter+engine+real forgejo-runner v13.3.0, run 1 RESULT_SUCCESS, log served via hub API; non-delegate patch path covered by the delegates check)*
- v1 deviations to revisit: engine runs as a Go sidecar container (target: in-process in hub per spec), job COBs written by the broker.

## Phase 6 — secrets (v1)

- [x] 6.1 SOPS/age files in the config repo (`secrets/hub.enc.yaml` hub-wide, `secrets/<alias>.enc.yaml` per repo); hub age identity from its node key via `ssh-to-age -private-key` — [Secrets](ci/secrets.md)
- [x] 6.2 Hub decrypts into `HUB_DATA/secrets.json` (0600) on each reconcile; engine injects into `Task.secrets` (verified via FetchTask: `{'MY_SECRET': ...}`); double masking: runner + engine's UpdateLog pass (log leaks: 0) — [Secrets](ci/secrets.md#injection)
- **Done when:** a workflow using `${{ secrets.X }}` sees the value and the log masks it. *(verified E2E: sops-encrypted secret in config repo → decrypted → in task → masked in log)*

## Phase 7 — docker image registry (v1)

- [x] 7.1 `registry` service (`registry:2`) + `registry-data` volume; Caddy `handle /v2/*` → registry — [docker-compose.yaml](deployment/docker-compose.md), [Registry](architecture/registry.md)
- [x] 7.2 Anonymous pull (GET/HEAD pass); push (write methods) requires a per-job token = HMAC(shared secret, alias), checked by the hub at `/auth/registry` (Caddy `forward_auth`), shared secret in `HUB_DATA/registry-secret` written by the engine; Bearer or docker Basic auth — [Registry](architecture/registry.md#access)
- [x] 7.3 Image naming `<hub-domain>/<repo-alias>:<tag>`; engine injects `HUB_REGISTRY_TOKEN` into task secrets; tag push triggers CI via the normal push trigger, the workflow pushes on `refs/tags/` — [Workflows](ci/workflows.md#pushing-docker-images-v1)
- **Done when:** `docker pull <hub-domain>/<alias>:v1.0.0` works anonymously after a tag-triggered CI run pushed it. *(verified: OCI blob+manifest push 201, anon pull 200, catalog lists repo; auth endpoint: read 200, write 401 without/with wrong token or wrong repo, 200 with valid token incl. Basic)*

## Phase 8 — operations + release polish

- [x] 8.1 Health/metrics: `/healthz`, `/readyz` (503 until config applied), `/metrics` on `HUB_METRICS_LISTEN` (off by default, never routed by the proxy) — [Operations](deployment/operations.md)
- [x] 8.2 `hub` admin CLI: `init`, `status`, `check`, `reindex`, `runner add`, `backup`, `gc`, `schema` (`doctor` deferred) — [Operations](deployment/operations.md#admin-cli)
- [x] 8.3 Release packaging: images pin Heartwood 1.11.0 + SHA-256 (images/*/Dockerfile); `scripts/release.sh` builds the web bundle and publishes per-file SHA-256 to `deploy/web-bundle.sha256` — [Web security](architecture/web-security.md#headers-and-scripts)
- [x] 8.4 `scripts/smoke.sh`: fresh RAD_HOME → init → config+repo → serve → healthz/readyz/web/repos/tree/raw/clone/admin-401/registry-auth/challenge — **SMOKE OK (11/11)**
- **Done when:** the smoke script passes from a clean checkout on a clean host. *(passes locally; docker-compose `up` on a real host is the remaining manual check — images build from pinned sources)*

## Definition of done for v1

All phase checkboxes above pass; v1 scope matches [Releases](goals.md#releases) exactly — nothing more, nothing less. Open the v2/v3 items only after v1 is green.
