# Identity

↑ [Index](../index.md)

**Versions ([Releases](../goals.md#releases)):** v1 has node keys, persons (profile RIDs) and admin-only login by rad ID from the config repo. Web device keys and browser-signed writes are v2; handles, web of trust, cross-hub login and device certificates are v3.

Two concerns are kept separate:

- **Authentication**: *who are you?* This is proven by a signature from a key that is linked to a person. No identity provider is involved, so it works on any hub.
- **Authorization**: *what may you do here?* This is decided per hub, from `hub.yaml` and the [web of trust](web-of-trust.md).

## Keys and persons

```mermaid
flowchart TB
    subgraph person[Person = profile repo RID rad:z3…]
        prof[profile.yaml<br/>handle, name, avatar,<br/>devices, vouches]
    end
    k1[Node key laptop<br/>did:key:z6Mk…L]
    k2[Node key desktop<br/>did:key:z6Mk…D]
    w1[Web device key<br/>hub A browser]
    w2[Web device key<br/>hub B browser]
    k1 -- delegate --> person
    k2 -- delegate --> person
    person -- "lists (signed commit)" --> w1
    w1 -- "cert, short-lived" --> w2
```

| Thing | What it is | Lifetime |
|-------|------------|----------|
| **Node key** | the existing Radicle key (`~/.radicle/keys`, Ed25519, SSH format) of each machine the person uses | long |
| **Person** | a Radicle repo, the *profile repo*. Its identity-document delegates are the person's node keys (threshold 1). Its RID is the person's stable ID | permanent |
| **Web device key** | a non-extractable Ed25519 key in one browser on one hub origin (WebCrypto, IndexedDB) | until revoked; listed in `profile.yaml` |
| **Device certificate** | a short-lived delegation to a web device key, issued by another web device key (cross-hub login) | ≤ 30 days |

Properties:
- A person can add or lose a machine without changing identity: they add or remove a delegate of the profile repo.
- All authority traces back to a profile-repo commit signed by a node key.
- The hub stores no private keys of persons.

## profile.yaml

```yaml
version: 1
handle: alice.example.org        # claim; see handles.md
also_known_as:
  - type: fedi
    id: "@alice@mastodon.social"
name: Alice Example
avatar: avatar.png                # file in the profile repo
devices:
  - did: did:key:z6MkWebA…
    kind: web
    origin: https://hub.example.org
    scope: [login, write, delegate]
    added: 2026-12-19
vouches: []                       # see web-of-trust.md
```

## Detail notes

- [Handles](handles.md) (v3): human-readable names verified by DNS, the hub, or the Fediverse Public Key Directory.
- [Login flows](login.md): v1 = admin login with an ssh-signed challenge; v3 = CLI pairing, cross-hub login, fallback when the home hub is down.
- [Signing web writes](web-signing.md) (v2): how browser keys author COBs, and merging.
- [Web of trust](web-of-trust.md) (v3): vouches, admission policy, revocation.
- [Federated login research](federated-login-research.md): survey of external federated identity systems (IndieAuth, AT Protocol, Nostr, ActivityPub, OIDC, DIDs/VCs, passkeys) and their fit with the Radicle identity model.
- [Permissions](permissions.md) (v2; v1 has the admin role only): Radicle rules, hub roles, moderation.
