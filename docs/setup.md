# First setup (v1)

Goal: a fresh host running a hub that serves the repos listed in a **private
config repo**. Spec: [spec/goals.md](../spec/goals.md#releases),
[deployment](../spec/deployment/deployment.md),
[private repos](../spec/architecture/private-repos.md#the-config-repo).

## 0. Prerequisites

- Linux x86_64/arm64 host, Docker Engine ≥ 24 with Compose v2
- `rad` CLI (Heartwood) on a machine you control, with your identity (`rad auth`);
  `sops`, `age`, `ssh-to-age` for CI secrets (all in `devbox.json`).
  `rad` uses `RAD_HOME=~/.radicle` by default (keys in `~/.radicle/keys/`,
  storage in `~/.radicle/storage/`); set `RAD_HOME` to use a different location.
  The hub containers use `RAD_HOME=/radicle` (the `radicle-home` volume).
- DNS: `HUB_DOMAIN` pointing at the host; ports 80/443 open (8776 for p2p)

## 1. Hub node key

```sh
cp deploy/.env.example deploy/.env     # set HUB_DOMAIN here; HUB_CONFIG_RID comes later
docker compose -f deploy/docker-compose.yaml run --rm hub init --no-config
```

Prints `HUB DID:` (the hub's node DID, bare `z6Mk…` form). The `age recipient:`
line shows `unavailable` in the v1 images (alpine no longer packages
`ssh-to-age`); derive the recipient on your admin machine from the hub's public
key — the stack is not up yet at this point, so use `run --rm` (or `exec`
once `up -d` has run):

```sh
docker compose -f deploy/docker-compose.yaml run --rm hub cat /radicle/keys/*.pub | ssh-to-age -i /dev/stdin
```

Use that recipient in the config repo's `.sops.yaml`. The node key lives in the
`radicle-home` volume — back it up (`docker compose exec hub hub backup /path`,
requires the hub service to be running).

## 2. Create the private config repo (as the admin)

The config repo's delegate must be **you**, so you create it with your own
`rad` identity — not by `hub init`:

```sh
mkdir hub-config && cd hub-config
git init -q -b main
# write hub.yaml: hub.hubs = [{did: <HUB DID>, role: main}], admins = [your rad ID],
# repos = []  (see deploy/hub-yaml.schema.json)
rad init --name hub-config --private --no-confirm
RID=$(rad .)
# allow the hub's node to fetch the private repo:
rad id update --allow "did:key:<HUB DID>" --title "allow hub node"   # revision is auto-accepted
rad sync
# put the RID into deploy/.env:
echo "HUB_CONFIG_RID=$RID" >> ../deploy/.env
```

## 3. Connect and start

The hub's node runs in the `radicle-node` compose service (port 8776). You do
**not** run `rad node connect` on the server — run it on **your own machine**
(the one whose `RAD_HOME` holds the config repo), dialing the hub once so
gossip can fetch the private config repo (the hub DID is on its allow list):

```sh
rad node connect "did:key:<HUB DID>@<hub-host>:8776"   # one-time, from your machine
cd deploy && docker compose up -d                   # default profile: proxy, node, hub, registry
docker compose --profile ci up -d                   # add CI (plain dind in v1)
```

Check: `curl https://<HUB_DOMAIN>/readyz` → `ready` once the reconciler has
applied the config repo.

## 4. Add repos

Add each repo to `hub.yaml` in the config repo (alias, rid, visibility, ci) as a
signed commit (`git commit` + `rad sync`) — you are a delegate, so no web
write is needed. The reconciler picks it up within seconds; the repo appears on
the dashboard and is seeded with scope `all`.

## 5. Log in

Your rad ID must be in `admins` in `hub.yaml` first. Then open
`https://<HUB_DOMAIN>/login`, get the challenge, and sign it with **existing
ssh tooling** — `ssh-keygen -Y sign` produces an SSHSIG signature the hub
verifies directly; no `rad-hub` CLI and no helper script needed
([login flows](../spec/identity/login.md#v1-login)):

```sh
printf '%s' "<challenge message>" > /tmp/msg
ssh-keygen -Y sign -n radicle-hub-login -f $RAD_HOME/keys/radicle /tmp/msg
cat /tmp/msg.sig        # paste this into the login page
```

(Alternative: `python3 scripts/sign-challenge.py "<did>" "<message>"` via
ssh-agent, raw Ed25519 signature — also accepted.)

Only IDs listed in `admins` are admitted.

## 6. CI runners and secrets

```sh
docker compose --profile ci up -d                       # starts engine + broker + runner + sandbox
docker compose exec hub hub runner add local           # prints uuid + token
# put them into deploy/runner.yaml as  token: "uuid:token"  and restart the runner:
docker compose --profile ci up -d --force-recreate ci-runner
```

CI secrets are SOPS/age files in the config repo (`secrets/hub.enc.yaml`,
`secrets/<alias>.enc.yaml`), encrypted to the hub's `age recipient:` (and your
own) — see [secrets](../spec/ci/secrets.md). The hub decrypts them on each
config change; workflows use `${{ secrets.NAME }}`.

## 7. Push images (CI only)

On a tag push, workflows can push to the hub's registry
(`<HUB_DOMAIN>/<repo-alias>:<tag>`); the engine injects `HUB_REGISTRY_TOKEN`
into the job. Pull is public. See [registry](../spec/architecture/registry.md).
