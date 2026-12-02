#!/usr/bin/env bash
# Upload a built tarball to Nexus raw-repo/obscura/, where mantis/Dockerfile downloads it.
#   NEXUS_URL    default nexus.perception-point.io
#   NEXUS_USER / NEXUS_PASSWORD   Nexus credentials with write access to raw-repo
# Refuses -dirty builds: Mantis must pin a tarball that maps to a commit.
set -euo pipefail
tarball="${1:?usage: upload.sh dist/obscura-<version>-<arch>-linux-stealth.tar.gz}"
name="$(basename "$tarball")"
case "$name" in *-dirty-*) echo "refusing to upload a -dirty build; commit and rebuild" >&2; exit 1 ;; esac
nexus="${NEXUS_URL:-nexus.perception-point.io}"
curl --fail -u "${NEXUS_USER:?}:${NEXUS_PASSWORD:?}" --upload-file "$tarball" \
  "https://${nexus}/repository/raw-repo/obscura/${name}"
echo "Uploaded https://${nexus}/repository/raw-repo/obscura/${name}"
