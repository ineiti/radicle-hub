# Goals and non-goals

↑ [Index](index.md)

## Goals

| # | Goal | Where specified |
|---|------|-----------------|
| G1 | Git storage and replication are provided by Radicle (Heartwood) | [Architecture](architecture/architecture.md) |
| G2 | All configuration is stored in a git repo (the *config repo*) | [hub.yaml](architecture/hub-yaml.md) |
| G3 | A web frontend with code, issues, patches (PRs) and project boards, with UX matching GitHub/Gitea | [UI](ui/ui.md) |
| G4 | CI/CD pipelines with secrets, in standard syntax, with strong isolation | [CI/CD](ci/ci.md) |
| G5 | Easy to move: a hub can be rebuilt anywhere from the network alone | [Fallback hub](deployment/fallback-hub.md) |
| G6 | One identity (Radicle DID) is used to log in to any hub, and admission is governed by a web of trust | [Identity](identity/identity.md) |
| G7 | Deployable as a single `docker-compose.yaml` | [docker-compose.yaml](deployment/docker-compose.md) |

In **v1**, G3 covers code browsing only and G4 runs on plain Docker; G5 and the web-of-trust part of G6 arrive in v3. See Releases below.

## Releases

- **v1** — the first usable hub: setup, login, code browsing, CI/CD and a docker image registry, as a single `docker-compose.yaml`.
  - *Setup:* a private Radicle config repo identified by `HUB_CONFIG_RID`; the hub's node DID is on its allow list; bring-up with one `rad node connect <hub-did>` ([Private repositories](architecture/private-repos.md#the-config-repo)).
  - *Login:* admin-only admission — only rad IDs listed in the config repo can log in, and the admin adds new IDs. The login challenge is signed with existing ssh tooling (ssh-agent or `rad`), no `rad-hub` CLI; the session is a cookie, and the node→session binding is stored hub-local ([Login flows](identity/login.md)).
  - *Web UI:* code browsing (tree/file/blame), CI runs with logs and artifacts, and an admin page to add/remove repos. No issues, patches or projects, and no browser-signed writes.
  - *CI/CD:* `push` runs automatically for valid commits; `patch` runs only when authored by a delegate of that repo; secrets (SOPS/age), artifacts and logs are included; plain Docker sandbox in v1 (gVisor from v2) ([CI/CD](ci/ci.md)).
  - *Docker image registry:* path-based OCI endpoint `/v2/*` on the same domain, blobs in a hub-local volume, push only from CI jobs on tag push, pull public, image names `<hub-domain>/<repo-alias>:<tag>` ([Registry](architecture/registry.md)).
  - Hub API `/api/hub/v1` (reads, session auth, admin actions).
  - Only the config repo is private; all project repos are public. No fallback hub.
- **v2** — collaboration and scale:
  - issues and patches UI, with browser-signed web writes ([Signing web writes](identity/web-signing.md));
  - repo/group hierarchy with size quotas (groups can contain groups or repos; a "leftover" size for everything outside groups);
  - private project repos with hub enforcement ([Private repositories](architecture/private-repos.md));
  - Gitea-compatible API subset ([API](architecture/api.md));
  - import from GitHub/GitLab/Gitea ([Import](ui/import.md));
  - gVisor sandbox and the approval flow for untrusted authors ([CI security](ci/ci-security.md));
  - hub roles, teams and moderation ([Permissions](identity/permissions.md)); in-app notification inbox.
- **v3** — to be defined; candidates:
  - project boards ([Projects](ui/projects.md));
  - fallback hub ([Fallback hub](deployment/fallback-hub.md));
  - handles (DNS, hub-reserved, fedi-pkd) and web-of-trust admission ([Identity](identity/identity.md));
  - cross-hub login with device certificates ([Login flows](identity/login.md));
  - multiple domains and package registries beyond docker images;
  - email notifications.

Assignments after v1 are provisional and may move between v2 and v3.

## Non-goals (v1)

- Hosting arbitrary third-party users at scale (that is GitHub.com's job). A hub serves a person, a team or a small organization.
- Sequential issue/PR numbers (see [URLs and IDs](ui/urls-and-ids.md)).
- Server-side custody of user signing keys (see [Signing web writes](identity/web-signing.md)).
- Wikis, pages hosting.
- Issues, patches and project boards in the web UI (v2/v3, see Releases).
- Running CI in a gVisor sandbox (v1 uses plain Docker; gVisor is mandatory from v2 — see [CI security](ci/ci-security.md)).
- Fallback hubs (v3).

## Main use case

1. A person runs a **main hub** that hosts their repos and runs CI (v1); issues, patches and projects are added in v2/v3.
2. With the same identity, they log in to **other people's hubs** and contribute there (from v3, with cross-hub login).
3. When the main hub is down, they start a **fallback hub** that serves everything from the Radicle network until the main hub is back (v3).

```mermaid
sequenceDiagram
    actor U as User
    participant A as Main hub A
    participant N as Radicle network
    participant B as Fallback hub B
    U->>A: daily work (web + rad CLI)
    A->>N: replicate repos, COBs, config repo
    Note over A: A goes down
    U->>B: docker compose up (HUB_CONFIG_RID=rad:…)
    B->>N: fetch config repo, then all listed repos
    B-->>U: same repos, issues, patches, boards, CI history
    U->>B: login (same DID), continue working
    Note over A: A comes back
    A->>N: fetch changes made via B
    U->>B: docker compose down
```

Details: [Fallback hub](deployment/fallback-hub.md).
