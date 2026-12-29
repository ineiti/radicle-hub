# URLs and IDs

↑ [UI / UX](ui.md)

**Versions ([Releases](../goals.md#releases)):** in v1, repository, commit and CI-run URLs work. Issue, pull-request, revision, project and user-handle URLs arrive with the v2/v3 UI. The git URLs below work in v1.

## Constraint

A link must resolve to the same object on **every hub** that serves the same config repo. Otherwise switching to a [fallback hub](../deployment/fallback-hub.md) breaks links. So hub-local sequential numbers (GitHub's `#123`) are not used.

## Scheme

| Object | Canonical ID | Short form | URL |
|--------|--------------|------------|-----|
| Repository | RID `rad:z4…` | alias `tools/radicle-hub` | `/tools/radicle-hub` and `/r/z4…` |
| Issue | COB object id (git oid, 40 hex) | first 7 hex, extended on collision | `/tools/radicle-hub/issues/a1b2c3d` |
| Pull request | patch COB object id | same | `/tools/radicle-hub/pulls/9f8e7d6` |
| PR revision | revision id | same | `/…/pulls/9f8e7d6/revisions/1c2d3e4` |
| Commit | commit oid | 7 hex | `/…/commit/0a1b2c3` |
| CI run | `ci.run` COB id | 7 hex | `/…/actions/runs/5e6f7a8` |
| Project | `project` COB id | 7 hex + slug | repo project: `/tools/radicle-hub/projects/4d5e6f7-roadmap`, hub project: `/projects/4d5e6f7-roadmap` |
| User | profile repo RID | verified [handle](../identity/handles.md) | `/@alice.example.org`, `/@alice@example-hub` and `/u/z3…` |

Rules:
- **Aliases come from `hub.yaml`**, so every hub sharing the config repo has the same aliases. The `/r/<rid>` and `/u/<rid>` forms always work, even for repos and users the config does not list.
- Short IDs are **always resolvable by prefix**: `/issues/a1b2` redirects to the full match, or shows a disambiguation page.
- In markdown, `#a1b2c3d` links to an issue or PR in the same repo, and `tools/radicle-hub#a1b2c3d` links across repos. Plain `#123` with ≤ 4 characters is **not** auto-linked, to avoid clashes with numbers in prose.
- **Imported items** keep their old URLs: `/<alias>/issues/<n>` and `/<alias>/pull/<n>` redirect to the object whose provenance line names that source number ([Import](import.md)). Only numbers of at most 6 digits are treated this way: short IDs have at least 7 characters, so they never collide.
- Handles are verified claims ([Handles](../identity/handles.md)). Mentions are stored as the profile RID, so they render correctly on any hub.

## Git URLs

| Purpose | URL |
|---------|-----|
| Radicle clone | `rad clone rad:z4…` |
| HTTPS read-only clone | `https://<hub>/tools/radicle-hub.git` |
| PR head for CI/checkout | `refs/pull/<patch-short-id>/head` (virtual ref on the HTTPS endpoint, mapped to the latest revision) |
