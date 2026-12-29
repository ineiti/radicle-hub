# Web security

↑ [Architecture](architecture.md)

**Version:** applies from v1 (code browsing, CI pages, admin, login). Rows about device-key signing and COB embeds concern the v2+ issues/patches UI; "multiple domains" is v3.

The CI side has its own threat model ([CI security](../ci/ci-security.md)). This page covers the web UI and the Hub API.

## Threats

| Attacker | Goal | Main defenses |
|----------|------|---------------|
| Author of hostile content (markdown, files in repos, attachments, SVG) | run script in the hub's origin, and so **sign writes with the visitor's device key** | sanitized rendering, strict CSP, raw content in a sandboxed opaque origin |
| Another website | make a logged-in visitor's browser act on the hub (CSRF, clickjacking) | `SameSite` cookies, `Origin` check, signatures on every write, `frame-ancestors 'none'` |
| Spammer with an identity | flood issues and comments, fill storage | web of trust, rate limits, quotas, moderation |
| Network peer | push huge namespaces into seeded repos | fetch-size limit, namespace quotas, node blocking |
| Thief of a cookie or token | act as the person | short sessions, scoped tokens, no write without a signature |
| Compromised hub | serve malicious web client code | limits below; the node key stays outside the browser |

The key fact: a WebCrypto key marked non-extractable can't be copied out, but **any script running in the hub's origin can use it**. XSS on the hub is therefore as bad as a stolen device key. Everything in the first row exists to prevent it.

## Rendering user content

- **Markdown** (GFM) is rendered on the server into HTML, then passed through an allowlist sanitizer (`ammonia`), with the same tag and attribute list as GitHub. No `style`, no event handlers, no `javascript:`/`data:` URLs except `data:image/png|jpeg|gif|webp` in `img`. Links to other hosts get `rel="noopener noreferrer nofollow ugc"`.
- **Mermaid** and math are rendered in the browser from the code block's text, with mermaid `securityLevel: 'strict'` (no HTML labels, no click handlers).
- **Repo files** in the file viewer: shown as escaped text, highlighted on the server. Images are shown with `<img>` from the raw endpoint. SVG is shown only with `<img>`, where scripts don't run.
- **Raw endpoint** (`/<alias>/raw/…`, `/api/hub/v1/…/raw/…`), **COB embeds** (attachments), **CI artifacts and logs**: served with
  - `Content-Security-Policy: sandbox; default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'` (opaque origin: no cookies, no access to the hub's storage or keys),
  - `X-Content-Type-Options: nosniff`,
  - `text/plain` for any type that could run script (HTML, SVG, XML, JS) unless downloaded; `Content-Disposition: attachment` for unknown types.

  With multiple domains (v3, [Releases](../goals.md#releases)), raw content moves to its own domain as well.
- **Size limits**: rendered markdown 1 MiB; embeds 10 MiB per file and 25 per operation; file viewer highlights files up to 1 MiB and shows larger ones as raw.

## Headers and scripts

All pages and API responses:

```
Content-Security-Policy: default-src 'self'; script-src 'self' 'nonce-…' 'strict-dynamic';
  object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self' https://*;
  img-src 'self' data: https:; connect-src 'self'; require-trusted-types-for 'script'
Strict-Transport-Security: max-age=63072000; includeSubDomains
Referrer-Policy: strict-origin-when-cross-origin
Cross-Origin-Opener-Policy: same-origin
Permissions-Policy: camera=(), microphone=(), geolocation=()
```

- `form-action https://*` is needed for the cross-hub login, which ends in a POST to the other hub ([Login flows](../identity/login.md#flow-2-cross-hub-login-sign-in-with-your-home-hub)).
- External images are loaded through the hub's image proxy (`/_img/<hmac>/<url>`), like GitHub's camo: visitors' IP addresses don't reach other hosts, and the proxy only passes image types, up to 10 MiB.
- The web client is built with Trusted Types enforced. Its JavaScript is built reproducibly from the hub release, and each release publishes the hashes of its bundle, so that anyone can check what a hub serves.

## Sessions, CSRF and tokens

- Session cookie `__Host-session`: `HttpOnly`, `Secure`, `SameSite=Lax`, 12 h idle timeout ([Login flows](../identity/login.md#session-rules)).
- Every state-changing request (`POST`, `PUT`, `PATCH`, `DELETE`) with a cookie must carry an `Origin` header equal to the hub's origin, else `403`. COB writes need the device key's signatures in addition.
- Personal access tokens (`rhp_` + 32 random bytes, base62) are accepted only in the `Authorization` header, never in cookies or URLs. The fixed prefix lets secret scanners find leaked tokens.

## Abuse and quotas

| Limit | Default | Configured in |
|-------|---------|---------------|
| COB writes per person | 30 / minute, 500 / day | `hub.yaml` → `limits` |
| new issues and PRs per person with level `known` | 10 / hour | same |
| login and pairing attempts per IP | 10 / minute | same |
| API reads per token or IP | 5000 / hour (GitHub's figure) | same |
| received pack per fetch | 500 MiB | radicle-node `limits.fetchPackReceive` |
| namespace size per repo (all refs of one author) | 1 GiB for delegates and `write` roles, 100 MiB for others | `hub.yaml` → `limits` |
| CI artifacts per repo | 5 GiB | same |

- Who may write at all is decided by the [web of trust](../identity/web-of-trust.md) and [permissions](../identity/permissions.md): unknown identities can't open issues through the hub.
- Content that arrives over Radicle from authors who are not allowed to write through the hub (e.g. `rad issue open` by an unknown identity) is still stored, because Radicle replicates it. The hub lists it under a separate "From unverified authors" filter, hidden by default, and does not notify about it.
- A namespace over quota is no longer indexed or shown, and the repo's maintainers see a warning. Repeat offenders are blocked by an admin ([Moderation](../identity/permissions.md#moderation)): the hub sets the node policy of their keys to `block`, so its node stops fetching from them.

## What a compromised hub can still do

The web client comes from the hub, so a compromised hub can serve code that signs writes with the device keys of people who use it while it is compromised. Limits:
- Device keys are per hub and per browser. The node key, which controls the person's profile and repo delegations, never enters a browser.
- A device key that is not a delegate can only write what any author can: comments, issues, patches, reviews. It cannot merge or change repo identities, unless it was made a delegate for web merge ([Signing web writes](../identity/web-signing.md#merging)).
- The person removes the device from `profile.yaml` with the `rad-hub` CLI ("log out everywhere", [Login flows](../identity/login.md#session-rules)). Every hub then stops accepting writes from it; earlier ones are marked "signed by a since-revoked device".
- Release bundle hashes (above) let others detect a modified client.
