# Signing web writes

↑ [Identity](identity.md)

**Version:** v2+ — browser-signed writes arrive with the issues/patches UI ([Releases](../goals.md#releases)). In v1 there are no browser writes; admin config changes are signed locally with ssh tooling ([Login flows](login.md#v1-login)).

## Principle

Radicle requires every COB operation to be signed by its author, and each author namespace to carry signed refs (`rad/sigrefs`). The hub keeps this property for web users:

- A web device key **is** a Radicle author (a `did:key`), with its own namespace in each repo it writes to.
- The hub builds the git objects. The browser signs the payloads. The hub writes the signed result.

Both signatures are raw Ed25519, which WebCrypto produces directly:

| Payload | Content | Known when |
|---------|---------|------------|
| ① COB change | the 20-byte git **tree OID** of the change (actions, manifest, embeds; no timestamp) | at prepare time; deterministic |
| ② sigrefs | the canonical text of the device key's refs, including the new COB **commit** OID | only after the COB commit is written |

A write therefore takes two browser signatures:

```mermaid
sequenceDiagram
    participant W as Browser (device key Kw)
    participant A as hub-api
    participant S as Storage
    W->>A: prepare {repo, cob type, action}
    A->>A: build change tree → payload ① (tree OID)
    A-->>W: payload ①, tree contents
    W->>W: recompute tree OID from the intended action, must equal ①
    W->>W: sign ① with Kw
    W->>A: commit {sig ①}
    A->>A: lock (repo, Kw), write COB commit + ref
    A->>A: build sigrefs → payload ②
    A-->>W: payload ②
    W->>W: check ② differs from the previous sigrefs only by the expected COB ref
    W->>W: sign ② with Kw
    W->>A: finalize {sig ②}
    A->>S: write sigrefs (namespace Kw), unlock
    A->>A: radicle-node: announce refs for namespace Kw
```

Rules:
- **No blind signing.** The web client recomputes the tree OID itself (git tree hashing in JavaScript). It checks payload ② against the **previous sigrefs of its own namespace**: the last payload it signed, kept in IndexedDB per (hub, repo). For a new browser session, the previous sigrefs come from the hub, and the client verifies their signature with its own public key, so it doesn't have to trust the hub. Payload ② must differ only by the expected COB ref. A compromised hub API can't get the browser to sign anything else.
- **Serialization.** Writes are serialized per (repo, device key). If the device's refs changed between commit and finalize, the hub rebuilds payload ② and asks again.
- **Abandoned writes.** A COB commit whose finalize never arrives is never announced: peers only fetch refs covered by signed refs. The hub resets the namespace to its last signed state after 10 minutes, or before the next prepare of the same device, so payload ② always differs from the previous sigrefs by exactly one ref.
- **Replication.** After finalize, the hub asks its node to announce the device namespace (`announce_refs_for`). Peers replicate it by gossip when they seed the repo with scope `all` (Radicle's default). Hubs always seed project repos with scope `all`. Peers that seed with `followed` don't see web-authored writes unless they follow the device key.

Verified by spike V1/V2 (`spikes/v1-v2-web-signing`) for creating issues and adding comments, including propagation by gossip ([Decisions](../decisions.md#to-verify)).

## Author resolution

Other Radicle tools see Kw as a separate author. The hub UI resolves it to the person:

```mermaid
flowchart LR
    op[COB op signed by K] --> q1{K is a delegate of<br/>a profile repo?}
    q1 -- yes --> p[person]
    q1 -- no --> q2{K listed in some<br/>profile.yaml devices?}
    q2 -- yes --> p
    q2 -- no --> q3{valid org.radiclehub.cert<br/>for K in the same repo?}
    q3 -- yes --> chain[verify issuer chain] --> p
    q3 -- no --> unk[shown as unverified did:key]
```

- The index stores the resolved key-to-person mapping and refreshes it when profile repos or certificate COBs change.
- A revoked device or an expired certificate does **not** invalidate earlier operations. The UI marks them "signed by a since-revoked device".

## Merging

Updating a repo's canonical branch requires a signature from a repo delegate (`xyz.radicle.id`). The web merge button works only if the maintainer's web device key is itself a delegate:

- Repo settings → "Enable web merge" shows a `rad-hub` command that adds the device key as a delegate (signed by the node key, threshold unchanged).
- Without that, the merge button shows the equivalent CLI command (`rad patch checkout`, `git merge`, `git push rad`).

## Non-goals

- Hub-held ("custodial") user keys.
- Signing with a node key inside the browser.
