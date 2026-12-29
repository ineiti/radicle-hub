# syntax=docker/dockerfile:1
# radicle-ci-broker 0.32.1 (pinned, as verified in spike V4) + hub-ci-adapter.
FROM rust:1.100-alpine AS adapter
WORKDIR /build
COPY Cargo.toml Cargo.lock* ./
COPY crates/hub-ci-adapter/ crates/hub-ci-adapter/
RUN apk add --no-cache musl-dev git && cargo build --release -p hub-ci-adapter

FROM rust:1.100-alpine AS broker
RUN apk add --no-cache musl-dev git pkgconfig openssl-dev openssl-headers && \
    cargo install --locked --root /out radicle-ci-broker@0.32.1

FROM alpine:3.21
RUN apk add --no-cache ca-certificates curl git
COPY --from=broker /out/bin/cib /usr/local/bin/cib
COPY --from=adapter /build/target/release/hub-ci-adapter /usr/local/bin/hub-ci-adapter
ENTRYPOINT ["cib", "process-events"]
