# API

↑ [Architecture](architecture.md)

| Release | API | Where | Writes |
|---------|-----|-------|--------|
| v1 | **Hub API**: the hub's own JSON API | hub, `/api/hub/v1` | signed by the person's key (browser device key or, via `rad-hub`, the node key) |
| v2 | **Gitea-compatible subset**, read-only | hub, `/api/v1` | – |
| v2 | **Gitea-compatible subset with writes** | `rad-hub api serve`, on `127.0.0.1` | signed locally by `rad-hub` with the node key |

A GitHub-compatible API is not planned: `gh` and most GitHub tooling depend on GraphQL and on GitHub-specific concepts (Apps, numeric IDs everywhere).

## Why writes need a signature, not just a token

Every issue, comment, review or patch is a COB operation that must be signed by its author's key ([Signing web writes](../identity/web-signing.md)). The hub never holds user keys. A token therefore authenticates a person for **reads and for starting a write**, but every write still needs the signatures of one of that person's registered keys. A stolen token alone cannot write anything.

```mermaid
flowchart LR
    subgraph v1
        web[web UI<br/>device key] --> hapi[Hub API<br/>/api/hub/v1]
        cli[rad-hub<br/>node key] --> hapi
        script[scripts with a token<br/>read only] --> hapi
    end
    subgraph v2
        tool[tea, IDE plugins,<br/>Renovate …] -- reads --> gapi[Gitea subset<br/>/api/v1 on the hub]
        tool -- reads + writes --> local[rad-hub api serve<br/>127.0.0.1, signs locally]
        local --> hapi
    end
```

## v1: Hub API

**Version:** v1. In v1 the API serves repos, files, commits, branches/tags, CI runs (logs, artifacts, status) and admin actions (add/remove repos, runner credentials). The issue, pull request, project, notification and search endpoints arrive with the v2/v3 UI features ([Releases](../goals.md#releases)). The COB write flow below is used from v2; in v1, admin configuration changes are signed locally with ssh tooling, not through browser signatures.

The web UI uses only this API, with no private endpoints, so everything the UI can do, a script can do too.

### Conventions

- Base path `/api/hub/v1`, JSON, on the hub's web listener. An OpenAPI 3.1 document at `/api/hub/v1/openapi.json` is generated from the Rust handlers.
- **Versioning:** within `v1`, changes are additive only (new fields, new endpoints). Removing or changing a field needs `v2`, and both versions are served for a deprecation period.
- **IDs** as in [URLs and IDs](../ui/urls-and-ids.md): responses carry full IDs. Requests accept full IDs, unique prefixes (≥ 7 hex) and repo aliases.
- **Pagination:** cursor based, `?limit=` (max 100) and `?cursor=`, with the next page in a `Link` header.
- **Errors:** `application/problem+json` (RFC 9457) with a stable `type` per error.
- **Rate limits** per person and per IP, announced in `RateLimit-*` headers.

### Authentication

| Client | Credential | Notes |
|--------|------------|-------|
| Anyone | none | public reads |
| Browser | session cookie, bound to the device key ([Login flows](../identity/login.md)) | `SameSite=Lax`; state-changing requests also check `Origin` ([Web security](web-security.md#sessions-csrf-and-tokens)) |
| Scripts, `rad-hub` | **personal access token** `Authorization: Bearer rhp_…` | created in *Settings → Tokens* or with `rad-hub token create` (which logs in with the node key, like flow 1) |

Tokens:
- Scopes: `read` (public and private repos the person can see), `write` (may start writes; signatures still required), `admin` (hub settings actions, for hub admins). Default expiry 90 days; at most 1 year.
- Stored only as hashes, in `hub-data`. They are hub-local like sessions: a fallback hub needs its own tokens.
- Listed and revocable in *Settings → Tokens*. A token is also revoked when the key that created it is removed from the person's profile.

### Reads

| Resource | Endpoints (examples) |
|----------|---------------------|
| Repos | `GET /repos`, `/repos/{repo}`, `/repos/{repo}/branches`, `/tags`, `/commits`, `/commits/{sha}`, `/compare/{base}...{head}` |
| Files | `GET /repos/{repo}/tree/{ref}/{path}`, `/blob/{ref}/{path}`, `/raw/{ref}/{path}`, `/archive/{ref}.tar.gz` |
| Issues | `GET /repos/{repo}/issues`, `/issues/{id}`, `/issues/{id}/comments` |
| Pull requests | `GET /repos/{repo}/pulls`, `/pulls/{id}`, `/pulls/{id}/revisions`, `/pulls/{id}/reviews`, `/pulls/{id}/diff` |
| Projects | `GET /repos/{repo}/projects`, `/projects` (hub projects), `/projects/{id}/items` |
| CI | `GET /repos/{repo}/actions/runs`, `/runs/{id}`, `/runs/{id}/jobs/{job}/logs`, `/runs/{id}/artifacts`; `GET /repos/{repo}/commits/{sha}/status` |
| People | `GET /users/{handle-or-rid}`, `/user` (self), `/user/notifications` |
| Search | `GET /search?q=&type=repos\|issues\|pulls\|code` |

Repo, issue and PR resources use GitHub's field names where the concept matches (`title`, `body`, `state`, `labels`, `assignees`, `created_at`, `html_url` …), so UI code and scripts written against GitHub need few changes. Radicle-only data is added under `radicle` (RID, COB id, author DID, verification state, delegates, seeding).

### Writes

All COB writes use the same three-step flow (see [Signing web writes](../identity/web-signing.md#principle)):

| Step | Request | Response |
|------|---------|----------|
| prepare | `POST /repos/{repo}/issues` (or `…/comments`, `…/pulls/{id}/reviews`, `…/labels` …) with the intended change | `202` with `write_id`, payload ① (tree OID) and the tree contents to check |
| commit | `POST /writes/{write_id}/commit {signature}` | payload ② (sigrefs) |
| finalize | `POST /writes/{write_id}/finalize {signature}` | `201` with the new or updated object |

- The request body of *prepare* has the same shape as the resource, so `POST /repos/{repo}/issues {"title": …, "body": …}` reads like GitHub's API.
- The signing key must be a registered key of the authenticated person: a web device key, or the node key when `rad-hub` makes the call.
- Writes that are not COB operations are plain requests with the right scope and role: creating and revoking tokens, CI re-runs and cancellations, notification read state, and admin actions that act on the hub itself (runner credentials). Hub configuration is not written through the API: it lives in the config repo and changes by signed commits ([hub.yaml](hub-yaml.md)).

## v2: Gitea-compatible subset

Gitea's REST API (`/api/v1`) is used by `tea`, IDE integrations, Renovate and many scripts, and Forgejo speaks it too. The hub serves a **read-only subset** of it:

- repos, contents, commits, branches, tags, issues, pull requests, comments, labels, users;
- authentication with the same personal access tokens (`Authorization: token …`, Gitea style);
- integer `number`s, derived from the object ID: the first 12 hex digits as an integer. They are stable on every hub, and the same objects as the hex short IDs. Imported items also answer to their original numbers ([Import](../ui/import.md)).

Writes against that API come from **`rad-hub api serve`**, a local server on `127.0.0.1` that exposes the same Gitea subset including writes. It turns each write into the Hub API's prepare/commit/finalize flow and signs both payloads with the node key. Tools are pointed at `http://127.0.0.1:<port>` with a random local token that `rad-hub` prints. No key leaves the machine.

Endpoints that do not fit Radicle stay unimplemented (`501`), e.g. repo transfer, webhooks of the Gitea kind, organisation management.
