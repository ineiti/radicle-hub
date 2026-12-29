#!/usr/bin/env bash
# Release packaging (spec/deployment/operations.md#upgrades): build the web
# UI reproducibly and publish the SHA-256 of every bundle file, so anyone can
# verify what a hub serves (spec/architecture/web-security.md).
set -euo pipefail
cd "$(dirname "$0")/../web"
npm ci
npm run build
echo "web bundle hashes:"
( cd build && find . -type f | sort | xargs sha256sum ) | tee ../deploy/web-bundle.sha256
