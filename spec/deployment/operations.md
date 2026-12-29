# Operations

↑ [Deployment](deployment.md)

## Backup and restore

Almost everything lives in Radicle and comes back from the network ([Data model](../architecture/data-model.md)). A hub's own backup is small:

| What | Where | Why |
|------|-------|-----|
| node key | `radicle-home/keys/` | the hub's DID: listed in `hub.hubs`, on private repos' allow lists, and the source of its age key for CI secrets |
| `.env`, `runner.yaml` | compose directory | domain, config RID, runner credentials |
| optional: `hub-data` | volume | keeps personal access tokens, full CI logs and artifacts; everything else in it is rebuilt |

**Restore** = a normal deployment with the saved key: copy `keys/`, `.env` and `runner.yaml`, run `docker compose --profile ci up -d`. The node re-fetches the config repo and all repos in `hub.yaml`, then `hub` rebuilds the index. Users log in again.

**Node key lost**: the hub gets a new DID. Proceed as for a new [fallback hub](fallback-hub.md) (v3): add the new DID to `hub.hubs` and `.sops.yaml`, run `sops updatekeys`, and add it to every private repo's allow list (the reconciler proposes the commands). Then remove the old DID. Repos are not affected otherwise, because a hub's node key is never a delegate of a project repo or the config repo.

`hub backup <dir>` writes the key and the compose files into `<dir>`, with the key encrypted to an age recipient or passphrase given on the command line.

## Upgrades

```sh
git pull                            # the hub's release tag: pins every image and the Heartwood version
docker compose --profile ci build --pull
docker compose --profile ci up -d
```

| Part | How it changes | Rule |
|------|----------------|------|
| SQLite index | versioned schema | on a version change, `hub` drops and rebuilds the index at startup; the old one is served until the new one is ready |
| sessions, tokens (`hub-data`) | embedded SQL migrations | forward only; the release notes state when a downgrade loses tokens |
| `hub.yaml` | `version:` field | a hub reads its own version and the previous one. A newer version than it knows is rejected: it keeps the last good config and shows admins an "upgrade this hub" banner |
| custom COB types | schema in the type's operations | additive only: new optional fields, unknown fields kept and ignored. A breaking change gets a new type name (`org.radiclehub.project.v2`) and a migration command |
| Radicle storage | Heartwood | each hub release pins one Heartwood release and is tested against it; storage migrations are radicle-node's own |
| CI images | pinned in the release | runner, gVisor check, smokescreen, act images, substituted action commits |

Main and fallback hubs can run different hub releases of the same minor version. Admins upgrade the fallback hub first: it then never rejects a config the main hub accepts.

## Health, metrics and logs

| Endpoint | Listener | Content |
|----------|----------|---------|
| `/healthz` | web | process alive (compose `healthcheck`) |
| `/readyz` | web | node connected, config loaded, index caught up with storage; else `503` with the reason |
| `/metrics` | `HUB_METRICS_LISTEN` (off by default, never routed by the proxy) | Prometheus format |

Metrics: requests and latencies per route, writes per type, signing failures, logins, peers connected, repos seeded and their sync lag, index lag, CI queue length per label, runs per result, job durations, sandbox memory, egress-proxy denials, disk use per volume.

Logs:
- JSON lines on stdout for `hub`; every service in `docker-compose.yaml` has log rotation (`max-size: 50m`, `max-file: 5`).
- Never logged: tokens, cookies, signatures' payloads, decrypted secrets, request bodies. IP addresses only in the proxy's access log.
- Egress-proxy denials and CI approval decisions are also shown to repo maintainers in the run's page, so they can fix an allowlist without host access.

## Retention and disk

```yaml
# hub.yaml excerpt
ci:
  retention:
    logs: 90d          # full logs; the summary and log digest stay in the COB forever
    artifacts: 30d     # also capped per repo, see below
```

- `hub gc` runs daily: removes expired logs and artifacts, abandoned writes ([Signing web writes](../identity/web-signing.md#principle)), and action mirrors not used for 30 days.
- `hub status` shows disk use per volume and per repo, the largest namespaces, and the quota state ([Web security](../architecture/web-security.md#abuse-and-quotas)).

## Admin CLI

Run as `docker compose exec hub hub <command>`.

| Command | Does |
|---------|------|
| `init [--no-config]` | create the node key (and the config repo); print DID and age recipient |
| `status` | versions, readiness, peers, repos and sync lag, disk, CI queue |
| `check [<path>]` | validate a `hub.yaml` (current or a local file) against the schema and this hub's version |
| `reindex [<repo>]` | rebuild the index |
| `runner add <name>` · `list` · `remove <name>` | runner credentials |
| `token list [<person>]` · `revoke <id>` | personal access tokens |
| `backup <dir>` | see above |
| `gc` | see above |
| `doctor` | host checks: Docker version, `runsc` registration and flags, ports, DNS for `HUB_DOMAIN`, clock |

Everything that changes the hub's *configuration* goes through the config repo, not this CLI ([hub.yaml](../architecture/hub-yaml.md)).
