# CI security

↑ [CI/CD](ci.md)

**Version:** v1 runs jobs in a **plain `docker:dind` sandbox** (no gVisor) with the egress proxy — a deliberate deviation, accepted for v1. From **v2** gVisor is mandatory and the rules below apply in full ([Releases](../goals.md#releases)).

## Threat model

| Attacker | Goal | Main defence |
|----------|------|--------------|
| Contributor with a malicious patch | steal secrets, tamper with the hub, pivot to the host or LAN | trust policy, no secrets on untrusted runs, sandbox, egress filter |
| Compromised dependency / action in a trusted run | same | sandbox, egress filter, scoped secrets, job token scope |
| Escaped job container | host root | gVisor around the whole sandbox; runner holds no long-lived secrets |
| Compromised runner | forge CI results | results signed by the hub, not the runner; runner tokens revocable |

## Isolation layers

The CI sandbox is a Docker daemon that runs **inside gVisor** ("Docker in gVisor"). Job containers are ordinary containers inside that sandbox. Everything a job does, including what its container runtime does, is executed against gVisor's user-space kernel, never directly against the host kernel.

```mermaid
flowchart TB
    subgraph host[Host kernel]
        subgraph sbx["ci-sandbox container (runtime: runsc = gVisor, NOT privileged)"]
            dockerd[inner dockerd<br/>runc, iptables off]
            subgraph job1["job container"]
                steps[workflow steps]
            end
            dockerd --> job1
        end
        runner[forgejo-runner container<br/>no host docker.sock<br/>cache proxy :4799]
        gw[job-gateway<br/>job, cache + runner routes only]
        egress[egress-proxy<br/>allowlist, no private ranges]
        hub[hub container]
    end
    runner -- "TLS :2376 (ci-docker net)" --> dockerd
    job1 -- "ci-jobs net (internal)" --> gw
    gw -- ":8081 job API" --> hub
    gw -- "/_cache → :4799 (ci-control)" --> runner
    runner -- "runner API, actions (ci-control)" --> gw
    job1 -- "ci-jobs net (internal)" --> egress
    egress --> internet((Internet))
```

| Layer | Mechanism | Stops |
|-------|-----------|-------|
| L1 | **Job container** inside the sandbox: namespaces of the gVisor kernel; no Docker socket | casual interference between jobs and the sandbox daemon |
| L2 | **gVisor (`runsc`)** around the whole sandbox: a user-space kernel; the host sees only a small, seccomp-filtered set of syscalls from the sentry | kernel exploits and syscall abuse; even a job started with `--privileged` sees only gVisor |
| L3 (optional) | **Remote runner** on a separate VM/microVM host (Kata, Firecracker), registered over HTTPS | an escape from L2 lands on a disposable machine |

Hard rules:
- The host `/var/run/docker.sock` is **never** mounted into the runner, the sandbox or jobs.
- No container in the compose file runs with `privileged: true`.
- `ci-sandbox` gets `cap_add: [ALL]` and `seccomp=unconfined`. Both apply only to gVisor's internal kernel and grant nothing on the host. They are allowed **only** together with `runtime: runsc`. The sandbox entrypoint fails closed: it refuses to start dockerd unless the kernel it runs on identifies as gVisor.
- **From v2: without gVisor (`runsc`) registered in the host's Docker, the `ci` profile does not start.** CI then requires a remote runner (L3). The hub refuses to execute jobs with weaker isolation. (v1 runs plain dind; see the version note above.)
- Job containers have resource limits (`ci.limits`) and a workspace that is deleted when the job ends. The sandbox as a whole is limited by the outer container's CPU and memory limits.
- The sandbox's `/var/lib/docker` must be a tmpfs (gVisor needs it as the overlay upper layer; a volume fails on images with file capabilities). Image layers therefore **count as sandbox memory**: the memory limit covers the tmpfs size plus running jobs. The image cache is discarded when the sandbox restarts.
- Before dockerd starts, the sandbox entrypoint sets up the sandbox's own firewall (gVisor's netstack, legacy `iptables`):
  - IP forwarding on; `FORWARD` policy `DROP`; job traffic may leave only through the `ci-jobs` interface, with SNAT to the sandbox's `ci-jobs` address (gVisor accepts SNAT rules only per protocol, `-p tcp` / `-p udp`). Jobs therefore never reach `ci-docker`, where the runner sits.
  - Traffic from job bridges to the sandbox's own dockerd ports (2375–2376) is dropped. Without that rule, a job could reach dockerd, and only the TLS client certificates (never mounted into jobs) would stand in the way.
- The host Docker's embedded DNS (`127.0.0.11`) does not answer inside the sandbox, which runs under gVisor: gVisor's network stack does not see the NAT rules Docker installs for it. (The inner dockerd's DNS works, so `services:` containers resolve by name inside a job's network.) The sandbox and the jobs therefore use fixed addresses: the compose file pins them, the sandbox gets `extra_hosts`, and the runner adds `--add-host` entries for `job-gateway` and `egress-proxy` to job containers. Jobs need no other names, because the egress proxy resolves everything else. External names do not resolve inside jobs, so tools must use `HTTP(S)_PROXY`.

Verified by spike V7 (`spikes/v7-gvisor-sysbox`). Running gVisor *inside* a Sysbox container does not work (locked mount flags, missing procfs entries), so the design uses gVisor as the outer layer.

## Network

- `ci-jobs` network: the sandbox and the `job-gateway` only. The gateway is the single CI entry point of the hub:
  - `/api/actions/*` (runner protocol) and `/_actions/*` (action proxy) go to the hub's runner API (`:8082`). `/api/actions/*` is accepted only from the `ci-control` subnet: the compose file pins the subnets, and the gateway matches `remote_ip`. Jobs come from the `ci-jobs` subnet and get `403`, and they never hold runner credentials anyway.
  - `/_cache/*` goes to the runner's cache proxy. It accepts only the random per-run keys the runner hands to its own jobs.

  What guards the runner on `ci-docker`: the sandbox's `FORWARD` policy keeps jobs off that network, but rules inside the sandbox are not trusted (see below). The guarantees that hold even if a job bypasses them are the cache proxy's unguessable per-run keys, the HMAC secret between cache proxy and cache server, and the TLS client certificates required by the sandbox dockerd. The runner exposes nothing else. The `FORWARD` rule is defense in depth.
  - Everything else goes to the hub's **job API** (`:8081`), which serves only checkout (git smart-HTTP), artifacts and status, and requires a job token or the runtime token.

  Jobs cannot reach the main API, the node control socket or the storage.
- The runner talks to the sandbox daemon on the internal `ci-docker` network, and to the hub's runner API and action proxy on the internal `ci-control` network. The runner has no internet access. See [Deployment](../deployment/deployment.md#topology).
- Egress from jobs: `ci-jobs` is an `internal` network, so jobs have no direct route out. Internet access goes through the **egress proxy** (HTTP/HTTPS `CONNECT`), which runs outside the sandbox. It refuses RFC 1918, link-local (cloud metadata `169.254.169.254`), ULA and the host's addresses, and can enforce a domain allowlist. Filtering inside the sandbox is not trusted: gVisor's `--allow-packet-socket-write`, needed for Docker in gVisor, lets jobs craft arbitrary packets. Jobs get `HTTP(S)_PROXY` set by the runner. Non-HTTP egress (e.g. raw SSH) is not available. `ci.egress: none | proxy` is set per repo.

## Trust policy

**v1:** only two cases exist — a canonical branch/tag update (possible only for delegates) runs automatically with secrets; a patch runs automatically **only if its author is a delegate of the repo**, without secrets. Everything else gets no run (the `needs_approval` flow is v2, evaluated with the [web of trust](../identity/web-of-trust.md)).

From v2, evaluated by the actions engine for every run, using the [web of trust](../identity/web-of-trust.md):

| Author of the triggering change | Runs | Secrets | Job token |
|---------------------------------|------|---------|-----------|
| delegate or `write` role ([Permissions](../identity/permissions.md)), protected ref (canonical branch, tag) | auto | ✓ (repo + matching environment) | read + write status |
| delegate or `write` role, patch | auto | – | read |
| trusted | auto (`auto_run: trusted`) | – | read |
| known / unknown | after approval by `approval_by` | – | read |

### Rules for untrusted patches

- Workflow files come from the **base** branch, not from the patch.
- Each new revision needs a new approval unless the author's level is `trusted` or higher.
- `pull_request_target`-like behaviour (running with secrets on a patch) does not exist.

### Job token

- Created per job and valid only for the job's duration plus 10 minutes.
- Scope: the triggering repo only. Read access to git and artifacts, plus write access to its own logs and status, and — in v1 — a short-lived token to push to that repo's image namespace at `/v2/*` ([Registry](../architecture/registry.md)). Write access to anything in Radicle is never granted: CI results are written as COBs by the **hub's** key after it validates the runner's report.

## Runners

- Runner credentials are created on the hub (`hub runner add` prints a UUID and a 40-hex token) and put into the runner's `server.connections` config. There is no registration exchange. Every runner call carries both values, and they are revocable in the admin UI.
- Runners are **ephemeral**: one job per runner process (`forgejo-runner` one-job mode). The process restarts between jobs.
