# Federated login research

↑ [Identity](identity.md)

Survey of existing federated identity systems that could be used for login to the hub frontend, and how compatible each is with the Radicle identity model ([decisions](../decisions.md) D7–D9, D20). **Status: research note, not a decision.**

Conclusion up front: the key-centric design holds. Every mainstream federated login either inserts an identity provider or registry (OIDC, Mastodon OAuth, `did:plc`) or anchors keys to a platform or a non-Ed25519 key format (passkeys, Nostr, AT Protocol). None can be the primary login without giving up something the spec requires: no IdP, Ed25519 node keys as root of trust, offline verifiability.

## Candidates

| System | Login mechanism | Keys | Fit |
|--------|-----------------|------|-----|
| [IndieAuth](https://indieauth.spec.indieweb.org/) / RelMeAuth | the user's own URL is the identity and runs the OAuth 2.0 authorization endpoint; client IDs are URLs, registration is DNS | none (authN is whatever the endpoint does) | good conceptual fit with Flow 2 |
| [AT Protocol OAuth](https://atproto.com/blog/oauth-atproto) | DID + OAuth 2.1 with PAR and DPoP (key-bound, sender-constrained tokens) | secp256k1; `did:plc` (Bluesky-operated directory) or `did:web` | partial: DPoP pattern yes, trust anchor no |
| [Nostr](https://nips.nostr.com/) (NIP-07, NIP-46, NIP-05) | browser extension signer or remote signer ("bunker") over relays; NIP-05 maps `name@domain` to a key via `.well-known` | secp256k1 | good as an additional method |
| ActivityPub / Mastodon OAuth | per-instance OAuth; identity is `@user@instance` | RSA/Ed25519 per instance | poor for login; right level is handle verification (fedi-pkd) |
| OIDC federation / SAML | central IdP in the middle of every login | — | rejected (D9) |
| [DIDs / Verifiable Credentials](https://www.w3.org/TR/vc-data-model-2.0/) (OpenID4VP, [Digital Credentials API](https://www.w3.org/TR/digital-credentials/)) | wallet presents signed credentials; verifier checks the issuer key offline | `did:key` supports **Ed25519** | compatible primitives, heavy ecosystem |
| [WebAuthn / passkeys](https://www.w3.org/TR/webauthn-3/) | platform authenticator, synced via platform accounts | P-256 (Ed25519 in WebAuthn L3) | rejected (D8) |
| Sign in with SSH key | — | Ed25519 (SSH format) | no browser standard exists; this is why Flow 1 exists |

## Detail per system

### IndieAuth / RelMeAuth

The user's site is the authorization endpoint; the client is identified by its URL, so there is no pre-registration. Conceptually this is Flow 2 ("sign in with your home hub") with a standard protocol, and its bidirectional-claim pattern matches the `dns` handle verifier.

Limits: authentication at the endpoint is whatever the user configured (password, email OTP), not a Radicle key signature. RelMeAuth is legacy; IndieAuth proper is the current spec.

Possible use (optional, additive): the home hub exposes an IndieAuth authorization endpoint, and other hubs accept logins via the person's handle URL.

### AT Protocol OAuth

DIDs plus OAuth 2.1 with PAR and DPoP. DPoP binds each token to a key proof — the closest mature analogue to the spec's device certificate plus per-write signatures.

Limits: `did:plc` is a central directory operated by Bluesky (conflicts with D1/D7), and AT Protocol keys are secp256k1, not Ed25519, so a Radicle node key cannot be an AT Protocol identity directly.

Possible use: none as primary login; borrow the DPoP pattern only if sessions ever need standard token binding.

### Nostr (NIP-07, NIP-46, NIP-05)

NIP-07 is a browser extension signer, NIP-46 a remote signer ("bunker") reached over relays, NIP-05 maps DNS-based identifiers to keys via `.well-known/nostr.json`.

Fit: NIP-46 is conceptually identical to Flow 1 (CLI pairing) — a remote key authorizes a browser key; NIP-05 is the same pattern as the `dns` handle verifier.

Limits: Nostr keys are secp256k1. A Nostr key cannot be a Radicle node key, but `did:key` supports secp256k1, so it could be listed as an additional device in `profile.yaml`.

Possible use (optional, additive): a NIP-46 remote signer as an alternative pairing path for Flow 1, for people who already have a Nostr signer.

### ActivityPub / Mastodon OAuth

Each instance is an OAuth provider and identity is `@user@instance`, bound to that instance — content federates, identity does not. The instance admin is the trust anchor. This is exactly what D20 rejected ("Fediverse handle as the primary handle, bound to one instance").

The spec already uses the Fediverse at the right level: `fedi-pkd` verifies handles, never authenticates.

### OIDC federation / SAML

A central IdP sits in the middle of every login. Rejected in D9 ("OIDC between hubs") and by `identity.md`'s "no identity provider is involved". Out of scope unless a hub later wants enterprise admission.

### DIDs and Verifiable Credentials

W3C VC 2.0, OpenID4VP/VCI, and the W3C Digital Credentials API (browser support only landing in 2026).

Fit: `did:key` with Ed25519 matches Radicle node keys exactly — the spec already writes them as `did:key:z6Mk…`. The device certificate (subject, issuer, aud, scope, notAfter) is essentially a verifiable credential.

Limits: the wallet ecosystem is immature, and the issuer-based trust model differs from the web of trust.

Possible use (optional, additive): align the device certificate format with the VC data model so a future OpenID4VP wallet could present it.

### WebAuthn / passkeys

Rejected in D8. Passkeys are per-origin (RP-scoped) and synced through platform accounts (iCloud, Google Password Manager), so the platform — not the profile repo — anchors the identity. Per-origin binding would actually suit per-hub device keys, but enrollment still needs the CLI flow, and platform sync means the key is not solely user-controlled. WebAuthn L3 adds Ed25519.

Possible use: revisit only as a device-key storage upgrade, never as the identity root.

### Sign in with SSH key

No browser standard exists; browsers cannot reach `ssh-agent`. This is precisely why Flow 1 (CLI pairing) exists. Confirms V3: there is no Radicle login to reuse.

## Mapping to the spec

```mermaid
flowchart LR
    subgraph ext[External systems]
        N46[Nostr NIP-46<br/>remote signer]
        IA[IndieAuth<br/>authorization endpoint]
        DPOP[ATProto DPoP<br/>key-bound tokens]
        N05[Nostr NIP-05<br/>DNS identifiers]
        VC[W3C VC data model]
    end
    subgraph hub[Hub spec]
        F1[Flow 1: CLI pairing]
        F2[Flow 2: cross-hub login]
        CERT[Device certificate<br/>+ per-write signatures]
        DNS[dns handle verifier]
        VCF[Certificate format]
    end
    N46 -. same pattern .-> F1
    IA -. same pattern .-> F2
    DPOP -. same pattern .-> CERT
    N05 -. same pattern .-> DNS
    VC -. align format .-> VCF
```

## Conclusion

The key-centric design (D7–D9, D20) holds up against the external landscape. Optional additions, none urgent, all additive:

1. **Nostr NIP-46 remote signer** as an alternative pairing path for Flow 1 (the Nostr key listed in `profile.yaml` devices).
2. **IndieAuth authorization endpoint on the home hub** as a standardized version of Flow 2 cross-hub login.
3. **Device certificate aligned with the W3C VC data model** for future OpenID4VP interop.

NIP-05-style DNS verification is already covered by the `dns` handle verifier (D20).

## Sources

- IndieAuth: [spec](https://indieauth.spec.indieweb.org/), [IndieWeb wiki](https://indieweb.org/IndieAuth)
- AT Protocol OAuth: [announcement](https://atproto.com/blog/oauth-atproto), [client guide](https://docs.bsky.app/docs/advanced-guides/oauth-client)
- Nostr: [NIP-46](https://nips.nostr.com/46), [NIP-05](https://nips.nostr.com/5), [NIP-07](https://nips.nostr.com/7)
- Fediverse identity: [One Login: Towards a Single Fediverse Identity on ActivityPub](https://thenewstack.io/one-login-towards-a-single-fediverse-identity-on-activitypub/)
- Verifiable Credentials: [VC Data Model 2.0](https://www.w3.org/TR/vc-data-model-2.0/), [Digital Credentials API](https://www.w3.org/TR/digital-credentials/)
- WebAuthn: [Level 3](https://www.w3.org/TR/webauthn-3/)
- Radicle identity model: [protocol guide](https://radicle.dev/guides/protocol)
