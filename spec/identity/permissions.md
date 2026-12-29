# Permissions

↑ [Identity](identity.md)

**Version:** v2+. In v1 the only hub role is **admin** (delegates of the config repo); teams, per-repo roles and moderation arrive in v2 with the issues/patches UI ([Releases](../goals.md#releases)).

Who may do what comes from two sources:

1. **Radicle rules**, enforced by every Radicle node and tool. They decide whether a COB operation or a ref update *counts*. The hub cannot extend them: an operation that Radicle rejects is ignored on every other hub and in `rad`.
2. **Hub roles** from `hub.yaml`. They govern what only the hub does: showing private repos in the web UI, running CI, using secrets, editing project boards and moderating this hub's view.

The hub never offers an action that Radicle would reject: a button appears only if the operation will be valid for everyone.

## Radicle rules (from the repo's identity document)

| Action | Who | Source |
|--------|-----|--------|
| open issues and patches, comment, review, react | anyone who can see the repo | `xyz.radicle.issue`, `xyz.radicle.patch` |
| edit, close or reopen own issue; edit, draft or archive own patch; edit or redact own comments | the author | same |
| label, assign, close others' issues, redact others' comments | **delegates** | same |
| merge a patch | delegates allowed by the canonical-ref rule of the target branch | `xyz.radicle.crefs` |
| update a canonical branch or tag | DIDs allowed by its canonical-ref rule, to its threshold (default: the delegates) | `xyz.radicle.crefs` |
| change delegates, threshold, visibility, allow list, canonical-ref rules | a threshold of delegates | `xyz.radicle.id` |

Because labelling and assigning are delegate-only in Radicle, there is no separate *triage* role: GitHub's triage and maintain roles both map to **maintainer = delegate**.

## Hub roles (from `hub.yaml`)

Per repo, a team or a person gets one role. Each role includes the ones above it.

| Role | Grants on this hub | Typical holders |
|------|--------------------|-----------------|
| `read` | see the repo if it is private ([Private repositories](../architecture/private-repos.md)) | collaborators, reviewers |
| `write` | CI runs automatically and with secrets on protected refs; approve CI runs of others; re-run and cancel runs; edit the repo's project boards | regular contributors |
| `maintain` | approve deployments to protected environments (if listed as `reviewers`); hide content in the repo's view (below) | delegates (automatic) |

Hub-wide:

| Role | Defined by | Grants |
|------|-----------|--------|
| **admin** | `admins` in `hub.yaml` = delegates of the config repo | change `hub.yaml` (by signed commit); runner credentials; hub-wide moderation; everything a `maintain` role grants, on every repo |
| `projects` | team permission in `hub.yaml` | create and edit hub project boards |

Delegates of a repo hold `maintain` on it automatically, whatever `hub.yaml` says.

```yaml
teams:
  core:
    members: [rad:z3ProfileAlice…, rad:z3ProfileBob…]
    permissions: [projects]           # hub-wide permissions
  reviewers:
    members: [rad:z3ProfileCarol…]

repos:
  - alias: tools/radicle-hub
    rid: rad:z4RadicleHub…
    teams: { core: write, reviewers: read }
    people: { rad:z3ProfileDave…: read }   # single persons, same roles
```

- Members are **persons** (profile repo RIDs), so a role covers all of a person's keys: node key and web device keys.
- A role is evaluated on each request from the current config. Removing someone from a team takes effect at the next reconcile.
- The web-of-trust level ([Web of trust](web-of-trust.md#what-each-level-may-do-defaults)) applies in addition: a role in `hub.yaml` implies at least the `trusted` level on that repo.

## Hub-enforced rights in COBs

Hub roles also guard the hub's own COB types, whose validation rules the hub defines ([Collaborative objects](../architecture/cobs.md#custom-types)):

- `org.radiclehub.project` in a repo: operations count if the signer is a delegate or has `write` on the repo in the current config; hub projects require `projects`. COB timestamps are set by the author, so roles cannot be checked "at the time of the operation": when someone loses `write`, their earlier board edits stop counting too.
- `org.radiclehub.ci.run`: `create`, `job.update` and `finish` count only from hub node keys in `hub.hubs`; `approve` counts if the signer has `write` on the repo or is in its `approval_by`.
- `xyz.radworks.job` is a native type that anyone can write; the hub shows CI results only from node keys in `hub.hubs`.
- `org.radiclehub.moderation` (below): operations count if the signer has `maintain` on the repo or is an admin.

Every hub that serves the same config repo evaluates these rules the same way.

## Moderation

Radicle has no deletion of other people's data: a delegate's redaction is the only native way to hide a comment, and it applies everywhere.

| Tool | Who | Effect |
|------|-----|--------|
| redact a comment | delegates | Radicle redaction: hidden in every tool |
| hide a comment, issue or patch on this hub | `maintain` (repo), admins (all) | hub-local: hidden in this hub's UI and API, with a "hidden by moderators" placeholder; still in Radicle storage |
| block a person | admins | hub-local: the hub stops seeding their namespaces, rejects their logins and writes, hides their content; listed in `hub.yaml` → `access.blocked` so every hub of the config applies it |

Hides are stored as an `org.radiclehub.moderation` COB in the repo itself, signed by whoever hid the item and naming a reason. Fallback hubs therefore show the same view, and a hide can be undone by the same roles. Blocks are hub-wide and change by signed commit to the config repo, like every admin setting.
