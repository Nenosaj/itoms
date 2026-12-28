#!/usr/bin/env bash
set -euo pipefail
docker run --rm --platform linux/amd64 -v "$PWD:/work" -w /work \
  rust:1.100.1-trixie@sha256:197e079cca950a0a98a9f397bc58ba4a2f5880904437a92cd43c02bf42245401 \
  sh -ec 'rustup component add rustfmt && cargo fmt --all -- --check && cargo test --locked'
docker run --rm --platform linux/amd64 -v "$PWD/web:/work" -w /work \
  node:24-trixie-slim@sha256:dba4ec110a0d6a2f5c030319586a231e634325e344b80577e25f9cbf303aa6f7 \
  sh -ec 'npm ci && npm run lint && npm test'
