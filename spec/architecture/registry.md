# Docker image registry (v1)

↑ [Architecture](architecture.md)

**Version:** v1. This is a minimal OCI registry for container images built by CI — not the multi-domain, multi-format package registry planned for v3 ([Releases](../goals.md#releases)).

## Endpoint and routing

- Path-based on the hub's own domain: `https://<hub-domain>/v2/...` (OCI Distribution API). The proxy routes `handle /v2/*` to the `registry` service, not to the hub API ([docker-compose.yaml](../deployment/docker-compose.md)).
- Example: `docker pull <hub-domain>/tools/radicle-hub:v1.2.3`

## Storage

- Blobs, configs and manifests live in a hub-local Docker volume (`registry-data`), **not in Radicle**. Images are build outputs, not durable source state: losing the volume loses old images, and CI rebuilds them.

## Access

- **Pull is public**: anyone can `docker pull` without authentication.
- **Push is only from CI jobs.** There is no user-facing push credential and no external `docker push`. A CI job receives a short-lived registry token together with its job token ([CI security](../ci/ci-security.md#job-token)), scoped to that repo's image namespace, and pushes with `docker/login-action` + `docker/build-push-action` (or a plain `docker push`).

## Automatic push from CI

- A push of a **tag** to a repo's canonical branch triggers CI as usual (`push`), and the workflow's image step pushes the built image automatically. No other trigger pushes images.
- Image naming: `<hub-domain>/<repo-alias>:<tag>`, where `<tag>` is the git tag name (e.g. `v1.2.3`) and the alias comes from `hub.yaml`, so image names are stable across hubs serving the same config repo.

## Non-goals (v1)

- Retention/garbage-collection policy, image signing (cosign), replication to other hubs or public registries, other package formats (npm, cargo, …), multiple domains, authenticated pull.
