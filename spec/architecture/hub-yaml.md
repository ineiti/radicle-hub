# hub.yaml: the config repo

↑ [Architecture](architecture.md)

**Version:** the config repo itself is v1 (private; `HUB_CONFIG_RID`). In v1 `hub.yaml` carries only `hub`, `admins`, `access` (rad IDs allowed to log in), `repos` (alias, rid, visibility, ci) and `ci`. `teams`, `handles`, `identity`, `projects` and per-repo roles are v2/v3 ([Releases](../goals.md#releases)).

The config repo is an ordinary Radicle repo. Its delegates are the hub admins, so every change to it is a signed commit by an admin. The [reconciler](architecture.md) watches its canonical `main` branch and applies it.

## Layout

```
hub.yaml                 # this schema
secrets/
  hub.enc.yaml           # hub-wide CI secrets (SOPS)
  <repo-alias>.enc.yaml  # per-repo CI secrets
  <repo-alias>/<env>.enc.yaml   # per-environment secrets
.sops.yaml               # SOPS creation rules (recipients)
```

## Example

```yaml
version: 1
hub:
  name: "Example Hub"
  url: https://hub.example.org      # informational; each hub serves its own host
  hubs:                             # node DIDs of hubs that serve this config
    - did: did:key:z6MkMainHub…
      role: main
    - did: did:key:z6MkFallback…
      role: fallback

admins:                             # persons (profile repo RIDs); the config repo's delegates are
                                    # the node keys of these persons, resolved via their profile repos
  - rad:z3ProfileAlice…

teams:                              # see identity/permissions.md
  core:
    members: [rad:z3ProfileAlice…, rad:z3ProfileBob…]
    permissions: [projects]         # hub-wide permissions

handles:                            # see identity/handles.md
  suffix: example-hub
  reserved:
    alice: rad:z3ProfileAlice…

identity:
  fedi_pkd:
    enabled: false
    directories: []
    quorum: 2

access:                             # see identity/web-of-trust.md
  read: public                      # public | members | trusted
  login: trusted                    # anyone | trusted | members
  blocked: []                       # person RIDs: no seeding, login or writes
  trust:
    roots: [rad:z3ProfileAlice…]
    max_depth: 2
    min_paths: 1

repos:
  - alias: tools/radicle-hub        # URL path, see ui/urls-and-ids.md
    rid: rad:z4RadicleHub…
    visibility: public
    teams: { core: write }          # role per team: read | write | maintain
    people: {}                      # role per person, same values
    ci:
      enabled: true
      auto_run: trusted             # members | trusted | anyone
      approval_by: [core]
  - alias: private/notes
    rid: rad:z2Notes…
    visibility: private             # must match the identity document, see architecture/private-repos.md
    people: { rad:z3ProfileBob…: read }

ci:
  runners:
    - name: local
      labels: [ubuntu-latest, docker]
  actions:
    default_url: https://code.forgejo.org
    allow: ["actions/*", "docker/*", "rad:z9Mirror…/*"]
    require_sha_pin: untrusted      # never | untrusted | always
    substitute:                     # served under the original name, any ref → this commit
      actions/upload-artifact:   { from: https://code.forgejo.org/forgejo/upload-artifact,   commit: 16871d9e8cfcf27ff31822cac382bbb5450f1e1e }
      actions/download-artifact: { from: https://code.forgejo.org/forgejo/download-artifact, commit: d8d0a99033603453ad2255e58720b460a0555e1e }
  limits: { cpu: 2, memory: 4g, timeout: 60m }
  retention: { logs: 90d, artifacts: 30d }   # see deployment/operations.md

limits:                             # see architecture/web-security.md#abuse-and-quotas
  writes_per_person: { minute: 30, day: 500 }
  namespace_size: { trusted: 1GiB, other: 100MiB }
  artifacts_per_repo: 5GiB

projects:
  default_status: [Todo, In progress, Done]   # options of the Status field, see ui/projects.md
```

## Reconciler behaviour

```mermaid
flowchart LR
    c[config repo main updated] --> v{valid schema?<br/>signed by delegate?}
    v -- no --> r[reject, keep last good config,<br/>show banner to admins]
    v -- yes --> s[seed policies for repos]
    s --> a[aliases, teams, access]
    a --> ci[ci-broker filters,<br/>runner labels]
    ci --> done[serve]
```

- The reconciler is idempotent. It runs on startup and on each update of the config repo.
- It only uses YAML (JSON Schema published in the repo). TOML is not accepted.
