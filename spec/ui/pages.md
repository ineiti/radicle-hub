# Pages

↑ [UI / UX](ui.md)

## Parity checklist

Versions per [Releases](../goals.md#releases).

| Area | Feature | Version | Notes |
|------|---------|---------|-------|
| Code | tree, file view, syntax highlight, raw, blame | v1 | |
| Code | branch/tag switcher, file finder `t` | v1 | |
| Code | README rendering, LICENSE detection | v1 | |
| Code | web editing of files | – | writes go through `git push rad` |
| Commits | history, commit diff, compare `a...b` | v1 | |
| Commits | checks / CI status on a commit | v1 | from `ci.run` COBs |
| Issues | list with filters (`is:open label:bug author:@x`), labels, assignees | v2 | filter syntax follows GitHub |
| Issues | create, comment, edit, close/reopen, reactions | v2 | browser-signed |
| PRs | list, conversation, commits, files changed | v2 | |
| PRs | review: inline comments, approve / request changes | v2 | maps to patch review verdicts |
| PRs | revisions timeline, "compare revisions" | v2 | Radicle strength, shown like force-push diff |
| PRs | create from the web (choose branch) | – | create with `git push rad HEAD:refs/patches` |
| PRs | merge button | v2 | only for maintainers whose web device is a delegate ([web signing](../identity/web-signing.md#merging)) |
| PRs | checks tab with CI status | v2 | from `ci.run` COBs |
| Actions | runs list, run detail, job log streaming, re-run | v1 | |
| Actions | approve run | v2 | approval flow arrives with the web of trust |
| Actions | manual dispatch with inputs | v2 | maintainers and members (roles are v2) |
| Projects | repo and hub projects, board view, drag & drop, custom fields, draft items | v3 | GitHub Projects model; table and roadmap views also v3 ([Projects](projects.md)) |
| Users | profile, devices, vouches | v2 | v1 has admin login only |
| Admin | config repo status, reconciler errors, runners | v1 | config itself is edited via git |
| Admin | add/remove repos shown on the hub | v1 | edits `hub.yaml` as a signed commit by a config-repo delegate (ssh-signed locally, no browser write in v1) |
| Search | code search | v1 | from the SQLite index |
| Search | issue search | v2 | |
| Notifications | in-app inbox | v2 | email in v3 |

## Write paths

**Version:** v2+. In v1 there are no browser-signed writes (no issues/patches UI); the admin's add/remove-repo action is a config-repo commit signed locally with ssh tooling ([Login flows](../identity/login.md)).

Every user-originated write is a COB operation signed in the browser. The hub only assembles and stores it.

```mermaid
sequenceDiagram
    actor U as User (browser)
    participant W as web UI
    participant A as hub-api
    participant S as Radicle storage
    U->>W: "Comment"
    W->>A: POST /api/hub/v1/repos/{repo}/issues/{id}/comments {body}
    A-->>W: write_id, payload ① (tree OID)
    W->>W: check and sign ① with device key (WebCrypto Ed25519)
    W->>A: POST /api/hub/v1/writes/{write_id}/commit {sig ①}
    A-->>W: payload ② (sigrefs)
    W->>W: check and sign ②
    W->>A: POST /api/hub/v1/writes/{write_id}/finalize {sig ②}
    A->>S: write change + sigrefs
    A-->>W: 201 comment
    S-->>S: radicle-node announces to peers
```

Details: [Signing web writes](../identity/web-signing.md), [API](../architecture/api.md#writes).
