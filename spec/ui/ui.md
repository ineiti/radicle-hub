# UI / UX

↑ [Index](../index.md)

**Reference rule:** when in doubt, do what GitHub does. Where GitHub and Gitea/Forgejo differ, follow GitHub unless Gitea's choice is clearly simpler. Radicle-specific concepts get GitHub names in the UI. The Radicle term is shown as a tooltip or secondary label.

## Concept mapping

| GitHub / Gitea | Radicle | UI label |
|----------------|---------|----------|
| Repository `owner/name` | RID `rad:z…` + alias from [hub.yaml](../architecture/hub-yaml.md) | Repository |
| Owner / organization | alias prefix (`tools/…`) | Namespace |
| Maintainer / write access | repo delegate (`xyz.radicle.id`) | Maintainer |
| Collaborator (hub-level) | team member in `hub.yaml` | Member |
| Fork | the contributor's own namespace in the same RID | Fork (implicit) |
| Pull request | patch | Pull request |
| PR force-push / new commits | patch revision | Revision (shown like GitHub's "force-pushed" timeline event) |
| Review / inline comment | patch review / code comment | Review |
| Merge | delegate updates canonical branch | Merge |
| Issue | issue | Issue |
| Project (board) | `org.radiclehub.project` | Project |
| Actions run | `org.radiclehub.ci.run` | Actions |
| Mirror / clone source | seed node | Seeds (repo sidebar) |
| User account | person = profile repo + device DIDs | User |

## Site map

```mermaid
flowchart TD
    home[Dashboard] --> repo[Repository]
    home --> explore[Explore]
    home --> hprojects[Hub projects]
    home --> user[User profile]
    home --> admin[Hub admin]
    repo --> code[Code: tree, file, blame]
    repo --> commits[Commits / branches / tags]
    repo --> issues[Issues]
    repo --> prs[Pull requests]
    repo --> actions[Actions]
    repo --> rprojects[Projects]
    repo --> rsettings[Settings]
    prs --> conv[Conversation]
    prs --> pcommits[Commits]
    prs --> files[Files changed + review]
    prs --> checks[Checks]
    actions --> run[Run → jobs → log]
    user --> devices[Devices & trust]
    admin --> config[Config repo status]
```

**Versions ([Releases](../goals.md#releases)):** v1 pages are the dashboard, repository code/commits, Actions, and the admin page (add/remove repos, config status, runners). Issues, pull requests, projects, user profiles/devices and hub projects arrive in v2/v3.

## Detail notes

- [URLs and IDs](urls-and-ids.md): GitHub-shaped URLs over hash-addressed objects.
- [Pages](pages.md): page inventory, parity checklist, write paths.
- [Projects](projects.md): repo and hub project boards, following the GitHub Projects model.
- [Import](import.md): GitHub, GitLab and Gitea/Forgejo repos into native Radicle issues and patches.

## Principles

- **Same muscle memory:** keyboard shortcuts (`t` file finder, `/` search, `g i` issues, `g p` PRs), tab order, markdown flavour (GFM: task lists, mentions, `#ref` links) and diff UI (split/unified, per-file "viewed").
- **Honest about decentralization:** items not yet replicated to this hub show a "syncing" badge, and authors are shown with their verification state (see [Web of trust](../identity/web-of-trust.md)).
- **Works without JavaScript for reading.** Pages are prerendered. Writes need JavaScript because they need [browser signing](../identity/web-signing.md).
