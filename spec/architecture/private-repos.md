# Private repositories

↑ [Architecture](architecture.md)

**Version:** v2+ for project repos. In **v1** only the config repo is private — that is plain Radicle mechanism (allow list, no hub enforcement needed), see [The config repo](#the-config-repo) below.

A private repo is a **Radicle private repo**. The hub adds no separate mechanism; it enforces the same rule in its web UI, API and CI.

## What Radicle provides

- The repo's identity document (`xyz.radicle.id`) has `visibility: private` with an `allow` list of DIDs. The repo is visible to its **delegates plus the allowed DIDs**.
- A node refuses fetches of the repo from any other node. It announces and relays its refs only to allowed peers, so public seeds never learn about it.
- Changing the visibility or the allow list is an identity update, signed by a threshold of delegates.

Two limits follow, and the UI states them where visibility is set:
- **Access control, not encryption.** Storage is plain git. Whoever operates a node that holds the repo can read it, including the operators of every hub that serves it.
- **No recall.** Making a repo private, or removing a DID, doesn't delete copies already fetched.

## Who must be on the allow list

```mermaid
flowchart LR
    doc[identity document<br/>visibility: private] --> d[delegates]
    doc --> allow[allow list]
    allow --> hubs[every hub serving the config<br/>hub.yaml hubs: main + fallback]
    allow --> people[node keys of people<br/>who clone with rad]
    hubs -. serve the web UI to .-> readers[people with the read role<br/>in hub.yaml]
```

| Who | Why on the allow list | Who adds it |
|-----|-----------------------|-------------|
| Each hub's node DID in `hub.yaml` → `hub.hubs` (main **and** fallback hubs) | the hub's node must fetch the repo. A fallback hub that is not listed **before** the main hub fails cannot serve the repo | a delegate, prompted by the hub |
| Node DIDs of people who clone or push with `rad` | their nodes fetch the repo | a delegate |
| Web-only readers | **not needed**: they read through a hub, and their web device keys never fetch | – |

Web device keys write into their own namespaces as usual, and those replicate to the allowed nodes.

## How the hub applies it

- **The identity document decides.** `visibility:` in `hub.yaml` states the intent. If the two disagree, the hub treats the repo as private if either says so, and shows admins a mismatch banner.
- The reconciler checks each private repo's allow list against `hub.hubs` and the people with the `read` role. If an entry is missing, it shows delegates a proposed identity update: the `rad id update --allow did:key:…` command, or a one-click web update if the delegate's web device key is a delegate ([Signing web writes](../identity/web-signing.md#merging)).
- **Web read access** ([Permissions](../identity/permissions.md)): a person can see a private repo if they are a delegate, if one of their keys is on the allow list, or if `hub.yaml` gives them the `read` role or higher on that repo.
- Everyone else gets **404, not 403**, everywhere: pages, Hub API, Gitea API (v2), HTTPS clone, raw files, archives, search results, CI logs and artifacts, and notifications.
- A reference to a private repo's issue or PR from a public page renders as "private reference" to people who can't see it.
- **CI** runs as for public repos. Logs, artifacts and statuses are readable only by people who can read the repo. The job COBs and `ci.run` COBs are stored in the private repo itself, so they stay private.

## The config repo

`hub.yaml` lists aliases, RIDs and teams. That reveals that private repos exist and what they're called. If that is sensitive, the config repo itself can be private, with an allow list of all hubs and admins. CI secrets in it are SOPS-encrypted either way ([Secrets](../ci/secrets.md)).
