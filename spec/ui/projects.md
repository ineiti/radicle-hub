# Projects

↑ [UI / UX](ui.md)

**Version:** v3 (not in v1/v2 — see [Releases](../goals.md#releases)).

## Standard followed

There is no open interchange standard for project boards. ForgeFed, iCalendar `VTODO` and the Gitea/GitLab boards each cover only parts of it. The de facto standard is the **GitHub Projects data model**, and radicle-hub follows it:

- A project is a set of **items** with typed **fields**, shown through **views**.
- Board columns are not a separate concept. They are the options of a single-select field (by default `Status`) that a board view groups by. The same project can therefore be shown as a board, a table or a roadmap without duplicating data.
- Import from and export to GitHub Projects use GitHub's GraphQL API, with the mapping 1:1 for all field types below. Table views export to CSV.

## Two scopes

| Scope | Stored in | Can contain | Who can edit | URL |
|-------|-----------|-------------|--------------|-----|
| **Repo project** | the project repo itself | issues and patches of that repo, draft items | repo maintainers, members with `write` on the repo | `/<alias>/projects/<id>` |
| **Hub project** | the config repo | issues and patches of any repo the hub knows, draft items | members of a team with the `projects` permission ([Permissions](../identity/permissions.md)) | `/projects/<id>` |

Both scopes use the same COB type, `org.radiclehub.project`, so they have the same features. A repo project travels with the repo: every hub and every Radicle peer that replicates the repo also has its boards.

## Data model

```mermaid
classDiagram
    class Project {
        <<org.radiclehub.project>>
        title: string
        description: markdown
        fields: FieldDef[]
        views: View[]
        items: Item[]
    }
    class FieldDef {
        id: string
        name: string
        type: text, number, date, single-select, iteration
        options: Option[] for single-select
        iterations: Iteration[] for iteration
    }
    class View {
        id: string
        name: string
        layout: board, table, roadmap
        groupBy: field id, Status for boards
        sortBy: field ids
        filter: query string
        visibleFields: field ids
    }
    class Item {
        id: string
        content: ObjectRef or DraftItem
        position: fractional-index
        values: map of field id to value
    }
    class ObjectRef {
        rid: RID
        type: issue, patch
        id: ObjectId
    }
    class DraftItem {
        title: string
        body: markdown
    }
    Project "1" *-- "many" FieldDef
    Project "1" *-- "many" View
    Project "1" *-- "many" Item
    Item --> ObjectRef
    Item --> DraftItem
```

Built-in fields are derived from the referenced issue or patch and are read-only in the project: Title, Assignees, Labels, Repository, Reviewers, Linked patches. Custom fields hold their values in the project.

Operations: `field.define/update/remove`, `option.add/rename/move/remove`, `view.create/update/remove`, `item.add/remove/move`, `item.set`, `draft.convert` (turns a draft item into a real issue).

## Views

All layouts arrive with projects in v3:

| Layout | Version |
|--------|---------|
| Board (group by single-select, drag & drop) | v3 |
| Table (sort, filter, inline edit) | v3 |
| Roadmap (date or iteration fields on a timeline) | v3 |

The filter syntax is the same as in the issue list (`label:bug assignee:@alice.example.org status:"In progress"`).

## Rules

- Items **reference** issues and patches and never copy them. Closing an issue does not move its item; a project can define an automation "closed → Done" (later).
- A repo project may reference only objects of its own repo. Cross-repo planning uses a hub project.
- Default options for `Status` come from `hub.yaml` → `projects.default_status`.
