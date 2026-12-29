# Handles

↑ [Identity](identity.md)

**Version:** v3 — in v1 only rad IDs are used and allowed by the configuration ([Releases](../goals.md#releases)).

A handle is a human-readable name for a person (a profile repo RID). Handles are **claims** made in `profile.yaml` and **verified** by pluggable verifiers. An unverified claim is never displayed as a handle.

## Verifiers

| Verifier | Handle form | Proof (both directions) | Server-independent | Status |
|----------|-------------|-------------------------|--------------------|--------|
| `dns` (primary) | `alice.example.org` | profile claims the domain; the domain points to the profile RID | yes (DNS only) | v3 |
| `hub` (fallback) | `alice@example-hub` | the hub's config repo reserves the name for the RID | depends on the config repo | v3 |
| `fedi-pkd` | `@alice@mastodon.social` | profile claims the account; trusted [Public Key Directories](https://publickey.directory) list one of the person's node keys for that actor | lookups yes; enrollment via the instance | v3, optional (spec is pre-1.0) |
| linked accounts | GitHub, GitLab, Bluesky, … | account shows a proof linking to the profile RID | no | informational only |

```mermaid
flowchart LR
    P[profile.yaml<br/>handle + also_known_as] --> D{dns}
    P --> H{hub}
    P --> F{fedi-pkd}
    P --> L{linked accounts}
    D -- TXT / .well-known → RID --> V[verified handles]
    H -- hub.yaml reservation → RID --> V
    F -- PKD quorum lists node key --> V
    L -- proof URL → RID --> I[profile badges only]
    V --> S[display: best verified handle]
```

## Claims in profile.yaml

```yaml
handle: alice.example.org            # primary claim (dns verifier)
also_known_as:
  - type: fedi                       # verified by fedi-pkd if the hub enables it
    id: "@alice@mastodon.social"
  - type: github
    id: alice
    proof: https://gist.github.com/alice/…   # must contain the profile RID
```

## dns verifier

The domain must confirm the claim, using either of:

- DNS: `_radicle-hub.alice.example.org. TXT "rid=rad:z3…"`
- HTTPS: `https://alice.example.org/.well-known/radicle-hub` → `{"rid": "rad:z3…"}`

The handle is verified when the claim in `profile.yaml` and the domain's answer agree. Domain handles are globally unique without a registry, and they resolve the same on every hub.

## hub verifier

For people without a domain. Names are reserved in the config repo:

```yaml
# hub.yaml
handles:
  suffix: example-hub          # from the config, not from the serving host name
  reserved:
    alice: rad:z3ProfileAlice…
```

The handle is displayed as `alice@example-hub`. The suffix comes from `hub.yaml`, so the main hub and a fallback hub show the same handle.

## fedi-pkd verifier

It uses Soatok's Fediverse Public Key Directory, an append-only, witnessed key-transparency log for ActivityPub actors. Radicle node keys are Ed25519 SSH keys, so they are stored as PKD auxiliary data of the existing `openssh` type. No new PKD extension is needed.

```mermaid
sequenceDiagram
    participant H as hub
    participant W as WebFinger (instance)
    participant K as PKD 1..N
    participant P as profile repo
    H->>P: claim: also_known_as fedi @alice@mastodon.social
    H->>W: resolve handle → actor ID
    loop each trusted directory
        H->>K: GET api/actor/:actor_id/auxiliary
        K-->>H: openssh aux data + inclusion proofs
        H->>H: verify inclusion proof
    end
    H->>H: quorum of directories lists a key that is a delegate of P?
    H-->>H: verified / not verified
```

Hub configuration:

```yaml
# hub.yaml
identity:
  fedi_pkd:
    enabled: true
    directories: [https://pkd1.example, https://pkd2.example]
    quorum: 2
```

Rules:
- The lookup goes to the directories, not to the actor's home instance, except for the WebFinger step, whose result is cached. Verification survives an instance outage.
- A **BurnDown** or revocation of the listed key removes the verification immediately and shows a warning on the profile.
- Enrollment is done by the person through `rad-hub handle fedi-enroll`. The CLI creates the PKD key (ML-DSA-44), sends `AddKey` and `AddAuxData` (the node key as `openssh`) through the user's instance, and recommends `Fireproof`.
- Known limit, accepted: an instance admin can enroll keys for a user who has not enrolled yet. The bidirectional claim in `profile.yaml` prevents this from producing a false verification, because the admin cannot write to the profile repo.

## Linked accounts

Each linked account needs a public proof on the account that contains the profile RID (gist, bio, post). They are shown as profile badges, never used as the displayed handle, and never used for authentication or [web-of-trust](web-of-trust.md) decisions.

## Display and mentions

- Display order: verified `dns` > `hub` > verified `fedi-pkd` > short profile RID (`z3…a1b2`).
- Mentions accept any verified handle (`@alice.example.org`, `@alice@example-hub`, `@alice@mastodon.social`) and are **stored as the profile RID**.
- Verification results are cached in the index and re-checked daily. A failing check keeps the last result for up to 7 days.
