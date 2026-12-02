#!/usr/bin/env bash
# Runs inside the builder image: /src = this repo (read-only), /dist = <repo>/dist.
set -euo pipefail
cargo build --profile release-dist -p obscura-cli --bins --features render,stealth
tar -C /target/release-dist -czf "/dist/${OBSCURA_TARBALL}" obscura obscura-worker
cd /dist && sha256sum "${OBSCURA_TARBALL}" | tee "${OBSCURA_TARBALL}.sha256"
