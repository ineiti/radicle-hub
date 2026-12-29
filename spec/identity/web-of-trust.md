# Web of trust

↑ [Identity](identity.md)

**Version:** v3. In v1 (and until v3), admission is admin-controlled: only rad IDs listed in the config repo can log in ([Login flows](login.md#v1-login)).

A hub must decide whether a person it has never seen may log in, open issues, or run CI. Persons vouch for each other in their profile repos, and each hub evaluates the resulting graph from its own roots.

## Vouches

Stored in the voucher's `profile.yaml`, so they are signed by the voucher's node key and replicated:

```yaml
vouches:
  - person: rad:z3ProfileBob…
    level: trusted          # known | trusted
    since: 2026-11-02
    note: "worked together on X"   # optional, public
```

| Level | Meaning |
|-------|---------|
| `known` | "this is a real person I have interacted with": enough to log in and open issues |
| `trusted` | "I would let this person run code on my CI" |

Revocation means removing the entry. Verifiers use only the **current** head of each profile repo.

## Evaluation

```mermaid
flowchart LR
    R((root:<br/>hub admins)) -- trusted --> B((Bob))
    R -- known --> C((Carol))
    B -- trusted --> D((Dave))
    C -- trusted --> E((Eve))
    D -- known --> F((Frank))
```

From `hub.yaml` → `access.trust`:

- `roots`: persons whose vouches count with depth 0, by default the admins.
- `max_depth`: maximum path length (default 2).
- `min_paths`: number of vertex-disjoint paths required (default 1, use 2 to resist a single compromised voucher).
- The effective level along a path is the **minimum** level of its edges, and `known` edges do not propagate `trusted`.

With `max_depth: 2` in the example above: Bob and Dave are *trusted*. Carol and Eve are *known* (Eve's path has a `known` edge). Frank is beyond depth 2, so he is *unknown*.

## What each level may do (defaults)

| Action | anonymous | unknown (logged in) | known | trusted | member | maintainer |
|--------|-----------|---------------------|-------|---------|--------|------------|
| read public repos | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| log in | – | per `access.login` | ✓ | ✓ | ✓ | ✓ |
| issues, comments, PRs | – | – | ✓ | ✓ | ✓ | ✓ |
| CI runs automatically | – | – | – (needs approval) | ✓ (no secrets) | ✓ | ✓ |
| CI with secrets | – | – | – | – | ✓ (protected refs) | ✓ |
| merge | – | – | – | – | per team | ✓ |

The CI-related rows are enforced by the actions engine ([CI security](../ci/ci-security.md)). *Member* means a role on the repo in `hub.yaml`, and *maintainer* a delegate ([Permissions](permissions.md)).

## Computation

- The hub fetches profile repos breadth-first from the roots, bounded by `max_depth`, and refreshes them on gossip announcements and at least daily.
- Results are cached in the index. Changes take effect within one refresh cycle.
- Fetch failures keep the last known state for up to 7 days, then drop the edge.
