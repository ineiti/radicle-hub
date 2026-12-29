# Importing from GitHub, GitLab and Gitea/Forgejo

↑ [UI / UX](ui.md)

**Version:** v2 (needs the issues/patches UI — see [Releases](../goals.md#releases)).

An import turns a repository on another forge into a Radicle repository with **native Radicle issues and patches** (`xyz.radicle.issue`, `xyz.radicle.patch`). The result works with every Radicle tool (`rad issue`, `rad patch`, the explorer, other hubs), not only with this hub. No custom COB types are used for imported content.

## Flow

The import runs in `rad-hub import`, on the machine of the person importing. Every COB operation must be signed by its author, and the hub never holds user keys ([Signing web writes](../identity/web-signing.md)). A local tool can sign thousands of operations with the person's Radicle key, without browser round trips.

```mermaid
sequenceDiagram
    actor M as Maintainer
    participant C as rad-hub import (local)
    participant F as Source forge API
    participant S as local Radicle storage
    participant H as Hub
    M->>C: rad-hub import github.com/owner/repo [--token …]
    C->>F: git clone --mirror (branches, tags, refs/pull/*/head)
    C->>S: rad init (maintainer = delegate)
    loop issues, then PRs, oldest first
        C->>F: fetch item, comments, reviews, attachments
        C->>S: create issue / patch, signed by the maintainer
    end
    C->>S: announce
    S-->>H: replicate (hub seeds the new RID)
    M->>H: add the repo to hub.yaml (alias, visibility)
```

`rad-hub import` is idempotent: run again, it imports only items it hasn't imported yet (it recognises them by their provenance line, see below). This allows a gradual switch while the old forge is still in use.

## Mapping

| Source | Radicle | Notes |
|--------|---------|-------|
| git branches, tags | repo refs | default branch kept |
| issue: title, body, labels | `xyz.radicle.issue` | |
| issue: open / closed (completed / not planned) | `open` / `closed` with reason `solved` / `other` | |
| issue comments | issue comments, in order, threaded where the source threads | |
| PR: title, body, labels | `xyz.radicle.patch`, one revision = the PR's final head (`refs/pull/N/head`) | earlier force-pushed heads are lost; they are not fetchable |
| PR open / draft | `open` / `draft` | |
| PR merged | patch **merged**: a merge action naming the commit that landed on the default branch (merge or squash commit) | valid because the importing maintainer is a delegate and that commit is an ancestor of the default branch |
| PR closed unmerged | `archived` | |
| PR comments, review comments | patch comments; inline review comments on the revision at file and line, where the commit is available | review verdicts (approve / request changes) become patch reviews with the original text |
| attachments, images in bodies | COB embeds | fetched and stored in the repo; links rewritten |
| assignees | assignees, if the source account maps to a DID (below) | otherwise named in the provenance line |
| milestones | labels `milestone:<name>` | projects import: v3 |
| reactions | dropped | |

## Authors and dates

Imported operations are **signed by the importing maintainer**, and their COB timestamps are the time of the import. The original authors never signed anything, so the import must not claim that they did.

Every imported issue, patch and comment starts with a machine-readable provenance line:

```markdown
> Imported from https://github.com/owner/repo/issues/123 · by @octocat · 2023-04-05T10:11:12Z
```

- The hub's index parses this line. The UI shows the original author and date, marked as "imported". It also keeps the old URLs working: `/owner/repo/issues/123` and `/…/pull/123` redirect to the imported object ([URLs and IDs](urls-and-ids.md)). The line is part of the COB, so this works on every hub, including a fallback hub.
- If a person's [profile](../identity/identity.md) links the source account as a verified linked account, the UI shows that person as the original author (still marked "imported").
- `#123` references inside imported text are rewritten to the imported objects' short IDs.

## Web UI

Repo creation in the web UI offers "Import from…". It shows the `rad-hub import` command to run, with the source URL and target filled in, and lists repos whose import is in progress (seen by their provenance lines). An in-browser import is not offered: it would need two browser signatures per operation and an open tab for the whole run.

## Non-goals

- Importing wikis, releases' binaries, CI history or GitHub Projects boards (boards: v3, into `org.radiclehub.project`).
- Two-way sync with the source forge.
