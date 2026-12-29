# CI/CD

↑ [Index](../index.md)

## v1 scope ([Releases](../goals.md#releases))

- **Triggers:** `push` runs automatically for valid Radicle commits (canonical branch or tag updates, which only delegates can make). `patch` (created/updated) runs only when the patch author is a delegate of that repo. `schedule` / `workflow_dispatch` / re-run: v2.
- **No approval queue in v1:** there is no `needs_approval` state; untrusted authors simply get no run (their patches are not delegate-authored). The approval flow arrives in v2 with the web of trust.
- **Isolation:** plain Docker (`docker:dind`) in v1 — a deliberate deviation; gVisor becomes mandatory from v2 ([CI security](ci-security.md)).
- **Secrets (SOPS/age), artifacts and run logs in the web UI:** all in v1 ([Secrets](secrets.md), [Workflows](workflows.md)).
- **Image push:** workflows can push docker images to the hub's registry on tag push ([Registry](../architecture/registry.md)).

## Choices

- **Syntax:** GitHub Actions workflows, the most widely known pipeline format. Existing `.github/workflows/*.yml` files run unchanged where possible.
- **Executor:** stock, unmodified `forgejo-runner` (based on `act`). The hub implements the Forgejo/Gitea Actions **runner protocol**, so any compatible runner can register, locally or on another machine.
- **Radicle integration:** `radicle-ci-broker` with a small `hub-ci-adapter`, so the hub fits the standard Radicle CI ecosystem.
- **Isolation:** from v2, jobs run in a Docker daemon that itself runs inside gVisor, and reach the internet only through an egress proxy (v1: plain Docker). Details: [CI security](ci-security.md).

## Run lifecycle

```mermaid
sequenceDiagram
    participant N as radicle-node
    participant BR as ci-broker
    participant AD as hub-ci-adapter
    participant E as actions engine (hub)
    participant R as forgejo-runner
    participant X as ci-sandbox
    N->>BR: event: refs fetched (push / patch revision)
    BR->>BR: filter (from hub.yaml via reconciler)
    BR->>AD: spawn, stdin: trigger JSON
    AD->>E: create run {rid, commit, patch?}
    E-->>AD: run id, run page URL
    AD-->>BR: stdout: triggered {run_id, info_url}, finished success (= accepted)
    E->>E: load workflows, evaluate trust policy
    alt needs approval
        Note over E: maintainer clicks "Approve and run"
    end
    E->>E: write ci.run COB (queued), add Run to xyz.radworks.job
    R->>E: FetchTask (long poll)
    E-->>R: job + per-job token (+ secrets if allowed)
    R->>X: create job containers (inside gVisor)
    X->>E: checkout via job API, upload logs/artifacts
    R->>E: UpdateTask / UpdateLog
    E->>E: update ci.run COB (finished, log digest), Finished on xyz.radworks.job
```

Triggers that do not come from node events (`schedule`, `workflow_dispatch`, re-run) are created directly by the actions engine.

The broker and the adapter only turn node events into run requests:
- The adapter speaks the broker's protocol v1: one `trigger` request on stdin (`event_type` `push` or `patch`, with repository, pusher or patch author, commits, patch revisions), and two responses on stdout.
- It hands the request to the engine and immediately answers `triggered` (run id, `info_url` = the hub's run page) and `finished: success`, which here means "accepted". The broker runs one adapter at a time by default and stops adapters after `max_run_time`, so an adapter that waited for approvals or long jobs would block the queue.
- The broker's own job COB writing is switched off (`update_job_cobs: false`). The engine writes `xyz.radworks.job` itself, for every run, including those not triggered by the broker ([COBs](../architecture/cobs.md)).
- For pushes, the trigger's `before` equals `after` (the new tip). The engine works out the commit range itself.
- The broker filter is `DefaultBranch`, `PatchCreated` or `PatchUpdated`, plus the repos from `hub.yaml`. Author trust is decided by the engine's trust policy, not by broker filters.

## State machine of a run

```mermaid
stateDiagram-v2
    [*] --> needs_approval: untrusted author
    [*] --> queued: trusted author
    needs_approval --> queued: approved
    needs_approval --> cancelled: rejected / superseded
    queued --> running
    running --> success
    running --> failure
    running --> cancelled
    success --> [*]
    failure --> [*]
    cancelled --> [*]
```

## Detail notes

- [Workflows](workflows.md): file locations, triggers, contexts, action resolution.
- [CI security](ci-security.md): threat model, isolation layers, trust policy.
- [Secrets](secrets.md): SOPS/age storage, injection, environments.
