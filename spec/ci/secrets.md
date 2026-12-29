# Secrets

↑ [CI/CD](ci.md)

**Version:** v1 (SOPS/age secrets are in the first release — see [Releases](../goals.md#releases)).

## Storage

Secrets live in the [config repo](../architecture/hub-yaml.md) as **SOPS** files encrypted with **age**. Keys are visible, values are encrypted, and diffs show which secret changed.

```yaml
# secrets/tools/radicle-hub.enc.yaml (as committed)
REGISTRY_USER: ENC[AES256_GCM,data:…,type:str]
REGISTRY_PASSWORD: ENC[AES256_GCM,data:…,type:str]
sops:
  age:
    - recipient: age1…mainhub       # from hub A node key (ssh-to-age)
    - recipient: age1…fallbackhub   # from hub B node key
    - recipient: age1…alice         # admin, for editing
  mac: ENC[…]
```

| Scope | File | Available to |
|-------|------|--------------|
| hub | `secrets/hub.enc.yaml` | all repos (trusted runs only) |
| repo | `secrets/<alias>.enc.yaml` | that repo |
| environment | `secrets/<alias>/<env>.enc.yaml` | jobs with `environment: <env>` that pass its protection rules |

Recipients are managed through `.sops.yaml` creation rules. The hub's age identity comes from its Radicle node key (Ed25519 → X25519, as `ssh-to-age` does), so no extra key has to be stored.

## Injection

```mermaid
sequenceDiagram
    participant E as actions engine (hub)
    participant R as runner
    participant J as job container
    E->>E: trust policy allows secrets?
    E->>E: decrypt only the referenced secrets (in memory)
    E-->>R: task payload incl. secrets (TLS)
    R->>J: env / masked values
    J-->>R: logs
    R->>E: logs (secrets masked by runner)
    E->>E: second masking pass before storing logs
```

- Decryption happens **only in the hub container**. The runner and the sandbox never hold an age key.
- Only secrets that the workflow references (`${{ secrets.X }}`) are sent.
- Logs are masked twice: by the runner, then by the hub, which also masks base64 and URL-encoded forms.

## Environments

```yaml
# hub.yaml excerpt
repos:
  - alias: tools/radicle-hub
    environments:
      production:
        branches: [main]
        reviewers: [team:core]     # manual approval before the job starts
```

## Operations

| Task | How |
|------|-----|
| add/edit a secret | `sops secrets/<alias>.enc.yaml`, then commit and `git push rad` |
| allow a fallback hub | add its age recipient in `.sops.yaml`, run `sops updatekeys`, commit |
| revoke a hub or admin | remove the recipient, run `sops updatekeys`, **rotate the secret values** (old values stay decryptable in git history) |
