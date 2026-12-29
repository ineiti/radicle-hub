# Collaborative objects (COBs)

↑ [Architecture](architecture.md)

Radicle COBs are CRDT-like operation logs stored as git refs. Every operation is signed by its author's key. The hub uses the native types as they are, and adds custom types under the namespace `org.radiclehub.*` (D18 in [Decisions](../decisions.md)).

## Native types (used unchanged)

| Type | GitHub concept | Version | Notes |
|------|----------------|---------|-------|
| `xyz.radicle.id` | repo settings: maintainers | v1 | delegates + threshold = maintainers |
| `xyz.radicle.issue` | Issue | UI in v2 | title, body, labels, assignees, comments, state |
| `xyz.radicle.patch` | Pull request | read in v1 (CI trigger), UI in v2 | revisions = force-pushes, reviews with inline comments, merges |
| `xyz.radworks.job` | Commit status / checks | v1 | one object per commit; one `Run` per CI run (UUID + URL of the hub's run page) and its `Finished` result. Written by the hub with the `radicle-job` crate. This is what other Radicle tools (radicle-httpd `/repos/{rid}/jobs/{sha}`, the explorer) show |

## Custom types

```mermaid
classDiagram
    class Project {
        <<org.radiclehub.project>>
        title: string
        fields: FieldDef[]
        views: View[]
        items: Item[]
    }
    class CiRun {
        <<org.radiclehub.ci.run>>
        hub: DID
        trigger: push | patch | schedule | manual
        commit: Oid
        patch: ObjectId?
        workflow: path
        jobs: Job[]
        status: queued | running | success | failure | cancelled | needs-approval
        logDigest: sha256
        logEmbed: gzip blob, optional, max 1 MiB
    }
    class Job {
        name: string
        status: string
        startedAt: time
        finishedAt: time
    }
    class Cert {
        <<org.radiclehub.cert>>
        subject: DID (device key)
        issuer: DID
        person: RID (profile repo)
        scope: login | write | delegate
        audience: hub DID
        notAfter: time
        signature: bytes
    }
    CiRun "1" *-- "many" Job
```

| Type | Stored in | Written by | Version | Operations |
|------|-----------|------------|---------|------------|
| `org.radiclehub.project` | the project repo (repo project) or the config repo (hub project) | see [Projects](../ui/projects.md#two-scopes) | v3 | see [Projects](../ui/projects.md#data-model) (full schema there) |
| `org.radiclehub.ci.run` | project repo | the hub's node key (`hub` field = that DID) | v1 | `create`, `job.update`, `finish`; `approve` (by a person) from v2 |
| `org.radiclehub.moderation` | the repo whose content is hidden | persons with `maintain` on the repo, admins | v2 | `hide {object, comment?, reason}`, `unhide` ([Permissions](../identity/permissions.md#moderation)) |
| `org.radiclehub.cert` | **every repo the certified device key writes to**, and the issuing hub's config repo | the certified device key itself, carrying the issuer's signature | v3 | `issue`, `revoke` |

Rules:
- `org.radiclehub.ci.run` holds what only the hub knows (jobs, approval, log digest). For each run the hub also adds a `Run` to the commit's `xyz.radworks.job`, and a `Finished` when the run ends, so every Radicle tool sees the status. Runs waiting for approval have no `Run` yet.
- CI runs from different hubs on the same commit coexist. The UI groups them by `hub`.
- Certificates travel with the writes. Before a certified device key writes its first operation in a repo, the hub writes the certificate into that repo (authored by the device key). Any hub that replicates the repo can therefore verify the author.
- Certificates are verifiable offline: a verifier checks `signature` against `issuer`, and the issuer chain back to the person's profile repo ([Web signing](../identity/web-signing.md)).
