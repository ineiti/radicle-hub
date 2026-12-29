# docker-compose.yaml

↑ [Deployment](deployment.md)

This is the reference file that the implementation must ship as `deploy/docker-compose.yaml`.

```yaml
name: radicle-hub

x-radicle-env: &radicle-env
  RAD_HOME: /radicle

services:
  proxy:
    image: caddy:2
    restart: unless-stopped
    ports: ["80:80", "443:443"]
    environment:
      HUB_DOMAIN: ${HUB_DOMAIN:?set HUB_DOMAIN}
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro      # reverse_proxy hub:8080; plus `handle /v2/*` → registry:5000 (v1 image registry)
      - caddy-data:/data
    networks: [edge]

  radicle-node:
    build: ../images/radicle-node                 # Heartwood release archive (static musl), version + SHA-256 pinned
    restart: unless-stopped
    command: ["radicle-node", "--listen", "0.0.0.0:8776"]
    environment: *radicle-env
    ports: ["8776:8776"]
    volumes: [radicle-home:/radicle]
    networks: [p2p]

  hub:
    build:                                       # hub-api + web UI + reconciler + actions engine
      context: ..                                # repo root: the Dockerfile COPYs web/, Cargo.toml, crates/
      dockerfile: images/hub/Dockerfile
    restart: unless-stopped
    environment:
      <<: *radicle-env
      HUB_DOMAIN: ${HUB_DOMAIN}
      HUB_CONFIG_RID: ${HUB_CONFIG_RID:-}   # optional for `hub init`; required for serve
      HUB_LISTEN: 0.0.0.0:8080                   # web + API (edge)
      HUB_JOB_LISTEN: 0.0.0.0:8081               # job API (checkout, artifacts), only via job-gateway
      HUB_RUNNER_LISTEN: 0.0.0.0:8082            # runner protocol + action proxy + broker engine API
    volumes:
      - radicle-home:/radicle                    # storage + node control socket
      - hub-data:/data
    depends_on: [radicle-node]
    networks: [edge, ci-control]

  registry:
    image: registry:2                            # digest pinned in the release
    restart: unless-stopped
    environment:
      REGISTRY_STORAGE_DELETE_ENABLED: "true"
      # push auth: bearer tokens issued by the hub per CI job (see architecture/registry.md);
      # pull is anonymous. Enforced via the registry token auth service in front of :5000.
    volumes:
      - registry-data:/var/lib/registry          # hub-local blobs, NOT in Radicle
    networks: [edge]

  ci-broker:
    profiles: [ci]
    build:                                       # radicle-ci-broker + hub-ci-adapter
      context: ..                                # repo root: the Dockerfile COPYs Cargo.toml, crates/hub-ci-adapter/
      dockerfile: images/ci-broker/Dockerfile
    restart: unless-stopped
    environment:
      <<: *radicle-env
      HUB_ENGINE_URL: http://hub:8082
    volumes: [radicle-home:/radicle]
    depends_on: [hub]
    networks: [ci-control]

  ci-runner:
    profiles: [ci]
    image: code.forgejo.org/forgejo/runner:${RUNNER_VERSION:?pin a version}
    restart: unless-stopped
    command: ["forgejo-runner", "one-job", "--config", "/config/runner.yaml"]   # ephemeral; restarted by compose
    environment:
      DOCKER_HOST: tcp://ci-sandbox:2376
      DOCKER_TLS_VERIFY: "1"
      DOCKER_CERT_PATH: /certs/client
    volumes:
      - ./runner.yaml:/config/runner.yaml:ro     # container.docker_host: "-", privileged: false, valid_volumes: [],
                                                 # server.connections.hub.url: http://job-gateway/ (becomes GITHUB_SERVER_URL)
                                                 # cache: enabled, proxy_port 4799, actions_cache_url_override http://job-gateway/_cache
                                                 # runner.envs: HTTP(S)_PROXY / http(s)_proxy=http://egress-proxy:4750, NO_PROXY=job-gateway
                                                 # container.options: --add-host=job-gateway:10.89.3.10 --add-host=egress-proxy:10.89.3.11
      - runner-data:/data
      - sandbox-certs:/certs:ro
    depends_on: [hub, ci-sandbox, job-gateway]
    networks:
      ci-control: { ipv4_address: 10.89.1.30 }
      ci-docker: { ipv4_address: 10.89.2.30 }

  ci-sandbox:
    profiles: [ci]
    build: ../images/ci-sandbox                   # docker:dind; entrypoint: forwarding + SNAT, drop job bridges → :2375-2376, then dockerd
    # v1: plain dind (no runsc). From v2 uncomment the gVisor lines and the entrypoint's refuse-unless-gVisor check:
    # runtime: runsc                             # gVisor; host needs runsc with --net-raw --allow-packet-socket-write
    # cap_add: [ALL]                             # applies to gVisor's internal kernel only; NOT privileged
    # security_opt: ["seccomp=unconfined"]       # inside gVisor only; needed by the inner runc
    command: ["--iptables=false", "--ip6tables=false"]
    restart: unless-stopped
    cpus: 4
    mem_limit: 8g                                # >= tmpfs (image cache) + memory of running jobs
    environment:
      DOCKER_TLS_CERTDIR: /certs
      HTTP_PROXY: http://egress-proxy:4750       # image pulls
      HTTPS_PROXY: http://egress-proxy:4750
      NO_PROXY: job-gateway
      JOBS_SUBNET_PREFIX: "10.89.3."             # the entrypoint lets jobs out only through this interface
    tmpfs:
      - /var/lib/docker:rw,exec,dev,suid,size=6g    # gVisor needs tmpfs as overlay upper layer; must be exec; counts as memory
    hostname: ci-sandbox                         # name in the dind TLS server certificate
    volumes:
      - sandbox-certs:/certs
    extra_hosts: ["egress-proxy:10.89.3.11", "job-gateway:10.89.3.10"]   # Docker DNS does not answer under gVisor
    networks:
      ci-docker: { ipv4_address: 10.89.2.20 }
      ci-jobs: { ipv4_address: 10.89.3.20 }

  egress-proxy:
    profiles: [ci]
    build:                                       # no upstream image: smokescreen built from a pinned tag
      context: ../images/egress-proxy
      args: { SMOKESCREEN_VERSION: "${SMOKESCREEN_VERSION:?pin a version}" }
    command: ["--listen-ip", "0.0.0.0", "--listen-port", "4750"]   # CONNECT + HTTP proxy, denies private ranges
    restart: unless-stopped
    volumes:
      - ./egress-acl.yaml:/etc/smokescreen/acl.yaml:ro   # optional domain allowlist (ci.egress)
    networks:
      ci-jobs: { ipv4_address: 10.89.3.11 }
      egress: {}

  job-gateway:
    profiles: [ci]
    image: caddy:2
    restart: unless-stopped
    volumes:
      - ./Caddyfile.jobs:/etc/caddy/Caddyfile:ro # /api/actions/* (remote_ip 10.89.1.0/24 only), /_actions/* → engine:8082;
                                                 # /_cache/* → ci-runner:4799; rest → engine:8081 (v1: engine sidecar; target: hub in-process)
    networks:
      ci-jobs: { ipv4_address: 10.89.3.10 }
      ci-control: { ipv4_address: 10.89.1.10 }

volumes:
  radicle-home:
  hub-data:
  registry-data:
  caddy-data:
  runner-data:
  sandbox-certs:

networks:
  edge:
  p2p:
  ci-control: { internal: true, ipam: { config: [{ subnet: 10.89.1.0/24 }] } }
  ci-docker:  { internal: true, ipam: { config: [{ subnet: 10.89.2.0/24 }] } }
  ci-jobs:    { internal: true, ipam: { config: [{ subnet: 10.89.3.0/24 }] } }   # jobs: only job-gateway and egress-proxy
  egress:                                        # egress-proxy's route to the internet
```

## Notes

- `registry` serves the v1 OCI endpoint: the proxy routes `handle /v2/*` to it. Pull is anonymous; push is authenticated with hub-issued per-job tokens and only from CI (no external `docker push`). Blobs live in `registry-data`, not in Radicle ([Registry](../architecture/registry.md)).
- In v1 `ci-sandbox` runs as plain `docker:dind` (the gVisor lines are commented out); from v2 `runtime: runsc` is mandatory ([CI security](../ci/ci-security.md), [Releases](../goals.md#releases)).
- `hub` is on `ci-control`, not on `ci-jobs`. Runners and jobs reach the hub only through `job-gateway`. The runner must use the gateway as its connection URL, because the runner exposes that URL to jobs as `GITHUB_SERVER_URL`.
- `ci-control` and `ci-docker` are `internal`, with no internet. Images are pulled by the sandbox daemon through the egress proxy. The runner clones actions from the hub's action proxy (`/_actions/*` on the gateway; see [Workflows](../ci/workflows.md#action-resolution-uses)). Jobs reach the runner's cache proxy only through the gateway (`/_cache/*`).
- `job-gateway` reaches `hub:8081` and `hub:8082` over `ci-control`. The hub's job API accepts requests only with a valid job token, and its other listeners reject requests carrying job tokens.
- The CI networks have pinned subnets and addresses: the gateway's `remote_ip` rule needs them, and so do the sandbox and jobs, which cannot use Docker's DNS under gVisor.
- In `Caddyfile.jobs`, the `/api/actions/*` rule uses nested `handle` blocks (proxy if from `ci-control`, else `403`). A `route` block is evaluated after `handle`, so the catch-all would win.
- `ci-jobs` is `internal`: jobs can reach only `job-gateway` and `egress-proxy`. Filtering happens outside the sandbox, because jobs inside gVisor can craft packets ([CI security](../ci/ci-security.md#network)).
- The `.env.example` lists `HUB_DOMAIN`, `HUB_CONFIG_RID`, `RUNNER_VERSION` and `SMOKESCREEN_VERSION`.
