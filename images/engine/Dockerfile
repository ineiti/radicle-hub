# syntax=docker/dockerfile:1
# CI actions engine (engine/, Go) + the Heartwood `rad` CLI (for delegate checks).
FROM golang:1.27-alpine AS build
WORKDIR /build
COPY engine/go.mod engine/go.sum ./
RUN go mod download
COPY engine/ ./
RUN go build -o /out/engine .

FROM alpine:3.21
ARG TARGETARCH
ARG VERSION=1.11.0
ARG SHA256_AMD64=91b92c9d44c801b5c3c414dd73ea5f7c2da5f066aaf21e45dcba4fcac1a22c5a
ARG SHA256_ARM64=f6b57651fd547f7b613cc51a7b32d8cf08ed675a6a2efc6bc75fe489d4dd51ca
RUN apk add --no-cache ca-certificates git curl xz openssh-client && \
    case "$TARGETARCH" in \
      amd64) A=x86_64-unknown-linux-musl;  S="$SHA256_AMD64" ;; \
      arm64) A=aarch64-unknown-linux-musl; S="$SHA256_ARM64" ;; \
    esac && \
    curl -fsSL "https://files.radicle.dev/releases/latest/radicle-${VERSION}-${A}.tar.xz" -o /tmp/radicle.tar.xz && \
    echo "$S  /tmp/radicle.tar.xz" | sha256sum -c - && \
    tar -xJf /tmp/radicle.tar.xz -C /tmp && \
    install -m0755 "/tmp/radicle-${VERSION}-${A}/bin/rad" /usr/local/bin/rad
COPY --from=build /out/engine /usr/local/bin/engine
ENTRYPOINT ["engine"]
