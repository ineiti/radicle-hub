# syntax=docker/dockerfile:1
# Heartwood release archive (static musl), version + SHA-256 pinned (V9).
# Source: https://files.radicle.dev/releases/latest/ (each archive also has a .sig)
FROM alpine:3.21 AS fetch
ARG TARGETARCH
ARG VERSION=1.11.0
ARG SHA256_AMD64=91b92c9d44c801b5c3c414dd73ea5f7c2da5f066aaf21e45dcba4fcac1a22c5a
ARG SHA256_ARM64=f6b57651fd547f7b613cc51a7b32d8cf08ed675a6a2efc6bc75fe489d4dd51ca
RUN apk add --no-cache curl ca-certificates xz
RUN set -e; \
    case "$TARGETARCH" in \
      amd64) A=x86_64-unknown-linux-musl;  S="$SHA256_AMD64" ;; \
      arm64) A=aarch64-unknown-linux-musl; S="$SHA256_ARM64" ;; \
      *) echo "unsupported arch $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    curl -fsSL "https://files.radicle.dev/releases/latest/radicle-${VERSION}-${A}.tar.xz" -o /tmp/radicle.tar.xz; \
    echo "$S  /tmp/radicle.tar.xz" | sha256sum -c -; \
    tar -xJf /tmp/radicle.tar.xz -C /tmp; \
    mkdir -p /out; \
    install -m0755 "/tmp/radicle-${VERSION}-${A}/bin/radicle-node" /out/radicle-node; \
    install -m0755 "/tmp/radicle-${VERSION}-${A}/bin/rad" /out/rad

FROM alpine:3.21
RUN apk add --no-cache ca-certificates git openssh-client
COPY --from=fetch /out/radicle-node /usr/local/bin/radicle-node
COPY --from=fetch /out/rad /usr/local/bin/rad
ENTRYPOINT ["radicle-node"]
