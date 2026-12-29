# syntax=docker/dockerfile:1
# radicle-ci-broker 0.32.1 (pinned, as verified in spike V4) + hub-ci-adapter.
FROM rust:1.100-alpine AS adapter
WORKDIR /build
COPY Cargo.toml Cargo.lock* ./
COPY crates/ crates/
RUN apk add --no-cache musl-dev git
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/build/target \
    cargo build --release --locked -p hub-ci-adapter && \
    install -m0755 /build/target/release/hub-ci-adapter /usr/local/bin/hub-ci-adapter

FROM rust:1.100-alpine AS broker
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/build/target \
    apk add --no-cache musl-dev git pkgconfig openssl-dev && \
    CARGO_TARGET_DIR=/build/target cargo install --locked --root /out radicle-ci-broker@0.32.1

FROM alpine:3.21
RUN apk add --no-cache ca-certificates curl git
COPY --from=broker /out/bin/cib /usr/local/bin/cib
COPY --from=adapter /usr/local/bin/hub-ci-adapter /usr/local/bin/hub-ci-adapter
ENTRYPOINT ["cib", "process-events"]
