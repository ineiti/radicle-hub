# Login flows

↑ [Identity](identity.md)

A browser cannot reach `ssh-agent`, so a browser session is always bound to a **web device key** that was authorized either by a node key (through the CLI) or by an already-authorized web device key on another hub.

## v1 login

**Version:** v1. Admission is admin-controlled, not web-of-trust:

- Only rad IDs listed in the config repo (`access` / admin list in `hub.yaml`) may log in; the admin ("system login" = anyone who can sign with a delegate key of the config repo) adds or removes IDs by a signed commit to the config repo.
- No `rad-hub` CLI: the browser shows a challenge, the user signs it locally with **existing ssh tooling** — node keys are Ed25519 SSH keys, so `ssh-agent` (or `rad` itself) produces the signature; the signed challenge is pasted back or posted by a tiny local helper. See [federated login research](federated-login-research.md#sign-in-with-ssh-key) for why the browser cannot reach ssh-agent directly.
- On success the hub sets a session cookie (`__Host-session` rules below) and records the node-DID→session binding **hub-local** (in `hub-data`, not in the config or profile repo).
- No handles are shown in v1; persons are identified by rad IDs (`rad:z3…`).

Flows 1–3 below are the full (v3) design; in v1, Flow 1's CLI pairing step is replaced by the ssh-signed challenge above, and Flow 2 (cross-hub) does not exist yet.

## Flow 1: CLI-assisted login (root flow, always available) (v3)

Used for the first login on a hub, and whenever nothing else works. It needs only the `rad-hub` CLI (a small companion to `rad`) and the node key.

```mermaid
sequenceDiagram
    actor U as User
    participant B as Browser (hub X)
    participant H as hub-api X
    participant C as rad-hub CLI
    participant P as Profile repo
    U->>B: open https://hubx/login
    B->>B: generate device key Kw (non-extractable)
    B->>H: POST /auth/pair {Kw.pub}
    H-->>B: pairing code "WXYZ-1234" + QR / rad-hub URL
    U->>C: rad-hub login https://hubx WXYZ-1234
    C->>H: GET /auth/pair/WXYZ-1234 → {Kw.pub, origin, nonce}
    C->>U: confirm "add browser device for hubx?"
    C->>P: commit devices += Kw (signed by node key), rad sync
    C->>H: POST /auth/pair/confirm {person RID, signed nonce}
    H->>P: fetch profile repo, verify Kw is listed
    H-->>B: session established (cookie bound to Kw)
```

- The pairing code expires after 5 minutes and can be used once.
- The CLI shows the hub origin and the browser's key fingerprint, and the browser shows the same fingerprint, so a phished pairing is detectable.
- Later logins in the same browser need only a challenge signed by Kw (no CLI).

## Flow 2: Cross-hub login ("Sign in with your home hub") (v3)

Lets a person who is logged in at hub A log in at hub B without the CLI, as long as hub A is reachable.

```mermaid
sequenceDiagram
    actor U as User
    participant BB as Browser @ hub B
    participant HB as hub-api B
    participant BA as Browser @ hub A
    participant HA as hub-api A
    U->>BB: "Sign in with home hub" (enters @alice@hubA or profile RID)
    BB->>BB: generate device key Kb
    BB->>HB: POST /auth/remote/start {Kb.pub, person}
    HB-->>BB: redirect hubA/authorize?aud=hubB-DID&key=Kb.pub&nonce=…
    BB->>BA: navigate
    BA->>HA: (existing session, Kw)
    BA->>U: consent screen: hub B, scopes, expiry
    BA->>BA: sign cert {subject Kb, issuer Kw, person, aud hubB, scope, notAfter} with Kw
    BA-->>BB: auto-submitted POST to hubB/auth/remote/finish with cert
    BB->>HB: POST /auth/remote/finish {cert}
    HB->>HB: fetch profile repo (via Radicle), check Kw listed with scope delegate
    HB->>HB: verify cert signature, aud, expiry, nonce
    HB->>HB: evaluate access policy (web-of-trust)
    HB-->>BB: session, cert stored and later published with Kb's first write per repo
```

- The certificate is returned in a POST body, never in a URL, so it does not end up in logs or `Referer` headers.

- Hub A's *server* never sees a private key. The certificate is signed in hub A's page by Kw.
- Certificates are scoped (`login`, `write`) and expire (default 30 days, max 30). Renewal repeats the flow.
- Hub B writes the certificate into every repo where Kb writes, so any hub that replicates those repos can verify Kb's operations ([Collaborative objects](../architecture/cobs.md#custom-types)).

## Flow 3: Home hub is down (v3; in v1 use the v1 ssh-signed login against any hub that serves the config)

Use Flow 1 against hub B. The node key is the root of trust and never depends on any hub.

## Session rules

- Session cookie `__Host-session`: `HttpOnly`, `Secure`, `SameSite=Lax`, 12 h idle timeout. CSRF and header rules: [Web security](../architecture/web-security.md#sessions-csrf-and-tokens).
- Each write still needs a fresh signature by the device key, so a stolen cookie alone cannot write.
- "Log out everywhere" removes the device from `profile.yaml` (CLI) or revokes the cert (hub UI).

There is no Radicle login to reuse: `rad web` no longer exists, and radicle-httpd is a read-only API without sessions ([Decisions](../decisions.md#to-verify), V3).
