# Radicle Hub: Specification

Radicle Hub is a self-hostable forge in the spirit of GitHub, GitLab and Gitea. Every piece of durable state lives in Radicle: git data, issues, patches, project boards, CI results and the hub configuration. A hub is therefore a disposable view onto the Radicle network. Any machine with `docker compose` can become a full hub, or a temporary fallback for one.

> **How to read this spec.** Open the **repo root** as an Obsidian vault. Clickable mermaid nodes do not resolve notes at the vault root, so opening `spec/` alone breaks some of them. The document goes top-down: this page → one overview note per area → detail notes. Each note starts with an ↑ link to its parent. In Obsidian, the nodes of the *navigation map* below can be clicked.

## System context

```mermaid
flowchart LR
    dev([Developer<br/>rad CLI + browser])
    visitor([Visitor<br/>browser])
    subgraph hubA[Radicle Hub A - main]
        A[hub + radicle-node + CI]
    end
    subgraph hubB[Radicle Hub B - fallback]
        B[hub + radicle-node + CI]
    end
    net[(Radicle network<br/>seeds & peers)]
    dev -- git push / rad --> net
    dev -- web UI --> A
    visitor -- web UI --> B
    A <-- gossip & replication --> net
    B <-- gossip & replication --> net
    dev -. "login with same identity" .-> B
```

## Navigation map

```mermaid
flowchart TD
    index --> goals
    index --> plan-v1
    index --> architecture
    index --> ui
    index --> identity
    index --> ci
    index --> deployment
    index --> decisions
    architecture --> data-model
    architecture --> cobs
    architecture --> hub-yaml
    architecture --> api
    architecture --> private-repos
    architecture --> web-security
    architecture --> registry
    ui --> urls-and-ids
    ui --> pages
    ui --> projects
    ui --> import
    identity --> handles
    identity --> login
    identity --> web-signing
    identity --> web-of-trust
    identity --> permissions
    identity --> federated-login-research
    ci --> workflows
    ci --> ci-security
    ci --> secrets
    deployment --> docker-compose
    deployment --> fallback-hub
    deployment --> operations
    class goals,plan-v1,architecture,ui,identity,ci,deployment,decisions,data-model,cobs,hub-yaml,api,private-repos,web-security,registry,urls-and-ids,pages,projects,import,handles,login,web-signing,web-of-trust,permissions,federated-login-research,workflows,ci-security,secrets,docker-compose,fallback-hub,operations internal-link;
```

## Contents

1. [Goals and non-goals](goals.md): what the hub must do, the main-hub/fallback-hub use case, and the v1/v2/v3 releases.
   - [v1 execution plan](plan-v1.md): phases and tasks to build v1 in this repo.
2. [Architecture](architecture/architecture.md): components and where each piece of state lives.
   - [Data model](architecture/data-model.md) · [Collaborative objects](architecture/cobs.md) · [hub.yaml](architecture/hub-yaml.md) · [API](architecture/api.md) · [Private repositories](architecture/private-repos.md) · [Web security](architecture/web-security.md) · [Docker registry (v1)](architecture/registry.md)
3. [UI / UX](ui/ui.md): GitHub/Gitea parity and concept mapping.
   - [URLs and IDs](ui/urls-and-ids.md) · [Pages](ui/pages.md) · [Projects](ui/projects.md) · [Import](ui/import.md)
4. [Identity](identity/identity.md): Radicle IDs as logins, and a web of trust across hubs.
   - [Handles](identity/handles.md) · [Login flows](identity/login.md) · [Signing web writes](identity/web-signing.md) · [Web of trust](identity/web-of-trust.md) · [Permissions](identity/permissions.md) · [Federated login research](identity/federated-login-research.md)
5. [CI/CD](ci/ci.md): GitHub-Actions-compatible pipelines with strong isolation.
   - [Workflows](ci/workflows.md) · [CI security](ci/ci-security.md) · [Secrets](ci/secrets.md)
6. [Deployment](deployment/deployment.md): a single `docker-compose.yaml`.
   - [docker-compose.yaml](deployment/docker-compose.md) · [Fallback hub](deployment/fallback-hub.md) · [Operations](deployment/operations.md)
7. [Decisions and open questions](decisions.md): the choices made and the facts that still need checking.
