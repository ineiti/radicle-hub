# syntax=docker/dockerfile:1
# hub: Rust binary (crates/hub) + static web UI (web/), on alpine.
# The Heartwood `rad` CLI is included for `hub init` (see spec/deployment/deployment.md).

FROM node:22-alpine AS web
WORKDIR /build/web
COPY web/package.json web/package-lock.json* ./
RUN npm install
COPY web/ ./
RUN npm run build   # → build/

FROM rust:1.100-alpine AS rust
WORKDIR /build
COPY Cargo.toml Cargo.lock* ./
COPY crates/ crates/
RUN apk add --no-cache musl-dev git
# BuildKit cache mounts: persist crate downloads and build artifacts across
# builds without baking them into image layers (add --cache-to/--cache-from
# type=registry in CI to share them between runners). The binaries must be
# installed out of the mounted target dir in the same RUN: COPY --from
# reads stage layers and cannot see cache mounts.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked -p hub -p hub-ci-adapter && \
    install -m0755 /build/target/release/hub /usr/local/bin/hub && \
    install -m0755 /build/target/release/hub-ci-adapter /usr/local/bin/hub-ci-adapter

FROM alpine:3.21
ARG TARGETARCH
ARG VERSION=1.11.0
ARG SHA256_AMD64=91b92c9d44c801b5c3c414dd73ea5f7c2da5f066aaf21e45dcba4fcac1a22c5a
ARG SHA256_ARM64=f6b57651fd547f7b613cc51a7b32d8cf08ed675a6a2efc6bc75fe489d4dd51ca
RUN apk add --no-cache ca-certificates git git-daemon curl xz openssh-client && \
    case "$TARGETARCH" in \
      amd64) A=x86_64-unknown-linux-musl;  S="$SHA256_AMD64" ;; \
      arm64) A=aarch64-unknown-linux-musl; S="$SHA256_ARM64" ;; \
    esac && \
    curl -fsSL "https://files.radicle.dev/releases/latest/radicle-${VERSION}-${A}.tar.xz" -o /tmp/radicle.tar.xz && \
    echo "$S  /tmp/radicle.tar.xz" | sha256sum -c - && \
    tar -xJf /tmp/radicle.tar.xz -C /tmp && \
    install -m0755 "/tmp/radicle-${VERSION}-${A}/bin/rad" /usr/local/bin/rad
COPY --from=rust /usr/local/bin/hub /usr/local/bin/hub
COPY --from=rust /usr/local/bin/hub-ci-adapter /usr/local/bin/hub-ci-adapter
COPY --from=web /build/web/build /app/web
ENV HUB_WEB_ROOT=/app/web
ENTRYPOINT ["hub"]
CMD ["serve"]
