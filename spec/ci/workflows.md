# Workflows

↑ [CI/CD](ci.md)

## Location

The engine reads the first directory that exists, in this order:

1. `.radicle-hub/workflows/`
2. `.forgejo/workflows/`
3. `.github/workflows/`

Workflows are read **from the base branch** for runs triggered by untrusted patches. A patch cannot change which workflow runs on it (see [CI security](ci-security.md#rules-for-untrusted-patches)).

## Trigger mapping

| GitHub event | Radicle source | Notes |
|--------------|----------------|-------|
| `push` | canonical branch or tag update by a delegate | `branches`, `tags`, `paths` filters supported |
| `pull_request` (`opened`, `synchronize`, `closed`, `reopened`) | patch created, new revision, merged/archived, reopened | runs on the revision head |
| `schedule` | engine cron | default branch only |
| `workflow_dispatch` | UI / API, with inputs | maintainers and members |
| `pull_request_target` | – | **not supported** (unsafe pattern) |
| `issues`, `issue_comment` | – | v2 (with the issues UI) |

## Pushing docker images (v1)

- A `push` of a **tag** also lets the workflow push an image to the hub's registry: `<hub-domain>/<repo-alias>:<tag>` ([Registry](../architecture/registry.md)).
- The job authenticates to `/v2/*` with the short-lived registry token issued alongside the job token; `docker/login-action` + `docker/build-push-action` (or a plain `docker push`) work unchanged. Pull is public; there is no external push.

## Contexts and environment

The engine fills the `github.*` context so that common actions work:

| Variable | Value |
|----------|-------|
| `GITHUB_SERVER_URL` | `http://job-gateway`: the runner always sets it to its own connection URL, so runners connect through the job gateway. `actions/checkout` builds `http://job-gateway/<alias>` |
| `GITHUB_REPOSITORY` | repo alias (`tools/radicle-hub`) |
| `GITHUB_SHA`, `GITHUB_REF` | commit; `refs/heads/…` or `refs/pull/<short-id>/head` |
| `GITHUB_TOKEN` | per-job token ([CI security](ci-security.md#job-token)) |
| `RADICLE_RID`, `RADICLE_PATCH_ID`, `RADICLE_AUTHOR_DID` | Radicle-specific extras |

`actions/checkout` works against the hub's read-only git smart-HTTP endpoint ([URLs](../ui/urls-and-ids.md#git-urls)).

## Action resolution (`uses:`)

The runner has no internet access (it sits only on internal networks). The **runner process** clones every `uses:` action with git before the steps run, from the default actions URL that the hub puts in each task (`forgejo_default_actions_url`). The hub sets it to its **action proxy**, `http://job-gateway/_actions`, which serves the actions over read-only git smart-HTTP. The proxy enforces the allowlist centrally and caches what it fetches in `hub-data`.

- `uses: owner/action@ref` is resolved by the proxy against `ci.actions.default_url` (e.g. `https://code.forgejo.org` or `https://github.com`).
- `ci.actions.allow` limits which actions may be used. A `rad:` prefix lets you use actions mirrored as Radicle repos, so CI still works when GitHub is unreachable.
- `ci.actions.require_sha_pin: untrusted` requires full commit SHAs in runs on untrusted patches.
- `docker://` and local `./` actions are allowed. They run inside the same sandbox.
- **Substituted actions.** `actions/upload-artifact` and `actions/download-artifact` are served from Forgejo's forks (`code.forgejo.org/forgejo/upload-artifact`, `…/download-artifact`) under their original names. The stock actions refuse to run unless `GITHUB_SERVER_URL` is `github.com`, `*.ghe.com` or `*.localhost`. The forks only remove that check; they implement artifact v4 and speak the same protocol. A `*.localhost` gateway name is not an option, because curl (and so git) always resolves `*.localhost` to 127.0.0.1.
  - The mapping is configured in `ci.actions.substitute` in [hub.yaml](../architecture/hub-yaml.md). Each entry names the source repo and the **commit** of the fork to serve, so the hub pins the code centrally.
  - Every ref of a substituted action (`@v4`, `@v7`, a tag or an upstream SHA) resolves to that pinned commit. Forgejo's forks already alias their newer major tags (`v5`–`v7`) to the same commit.
  - Substituted actions are therefore exempt from `require_sha_pin`, and the run log shows the substitution and the commit that ran.

## Runner labels

`runs-on` labels map to images in the runner config, e.g. `ubuntu-latest → ghcr.io/catthehacker/ubuntu:act-24.04`. Runners advertise their labels when they register, and `hub.yaml` names the labels each runner may use.

## Artifacts and caches

- **Artifacts:** the hub's job API implements the GitHub Actions artifact v4 service (Twirp `ArtifactService` plus blob upload and download through signed URLs, as in Forgejo). The runner points jobs at it through `ACTIONS_RESULTS_URL`, which is its connection URL. Jobs authenticate with the runtime token, an HS256 JWT issued by the hub per job, whose `scp` claim is `Actions.Results:<run>:<job>`. Storage is in `hub-data`, with 30-day default expiry.
- **Caches:** `actions/cache` (cache API v1) talks to the **runner's cache proxy**, which every runner runs and which keys each run with a random ID and signs requests to the cache server. The runner sets `cache.actions_cache_url_override: http://job-gateway/_cache`, and the gateway forwards `/_cache/*` to the runner's `cache.proxy_port`. Storage is the runner's built-in cache server, in `runner-data`. Remote runners keep their own caches.
- Artifacts are not replicated. The `ci.run` COB records their digests.
