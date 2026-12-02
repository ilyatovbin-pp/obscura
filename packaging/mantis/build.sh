#!/usr/bin/env bash
# Build the Linux tarball Mantis installs into its worker image (render + stealth, Ubuntu 22.04 glibc).
#   PLATFORM   linux/amd64 (default) or linux/arm64. Builds natively: V8 snapshots are per architecture.
# Output: dist/obscura-<version>-<arch>-linux-stealth.tar.gz (+ .sha256). Upload it with upload.sh.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
platform="${PLATFORM:-linux/amd64}"
arch=$([ "$platform" = "linux/arm64" ] && echo aarch64 || echo x86_64)
version="0.2.8-mantis-$(git -C "$repo" rev-parse --short HEAD)$(git -C "$repo" diff --quiet HEAD || echo -dirty)"
tarball="obscura-${version}-${arch}-linux-stealth.tar.gz"

mkdir -p "$repo/dist"
docker build --platform "$platform" -t obscura-mantis-build "$here"
docker run --rm --platform "$platform" \
  -e OBSCURA_TARBALL="$tarball" \
  -v "$repo:/src:ro" -v "$repo/dist:/dist" \
  -v obscura-mantis-target:/target -v obscura-mantis-cargo:/root/.cargo/registry \
  obscura-mantis-build
echo "Built dist/$tarball"
echo "Upload: packaging/mantis/upload.sh dist/$tarball"
echo "Then in mantis/Dockerfile set OBSCURA_TARBALL=$tarball and OBSCURA_SHA256=$(cut -d' ' -f1 "$repo/dist/$tarball.sha256")"
