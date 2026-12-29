# syntax=docker/dockerfile:1
# smokescreen egress proxy, built from a pinned tag (V14: no published image).
ARG SMOKESCREEN_VERSION=v1.0.1
FROM golang:1.27-alpine AS build
ARG SMOKESCREEN_VERSION
RUN apk add --no-cache git && \
    git clone --depth 1 --branch ${SMOKESCREEN_VERSION} https://github.com/blind-oracle/smokescreen /src && \
    cd /src && go build -o /out/smokescreen ./cmd/smokescreen

FROM alpine:3.21
RUN apk add --no-cache ca-certificates
COPY --from=build /out/smokescreen /usr/local/bin/smokescreen
ENTRYPOINT ["smokescreen"]
