# Mantis packaging

Mantis's worker image installs this fork from a tarball on Nexus. It holds the `obscura` and
`obscura-worker` binaries, built with `render,stealth` on Ubuntu 22.04, the worker image's glibc.

1. Commit on `mantis/fixes`. A `-dirty` build cannot be uploaded.
2. `packaging/mantis/build.sh` builds `dist/obscura-0.2.8-mantis-<sha>-x86_64-linux-stealth.tar.gz` and its `.sha256`.
   Use `PLATFORM=linux/arm64` for the arm64 image.
3. `NEXUS_USER=... NEXUS_PASSWORD=... packaging/mantis/upload.sh dist/<tarball>` uploads it to `raw-repo/obscura/`.
4. In mantis's `Dockerfile`, set `OBSCURA_TARBALL` and `OBSCURA_SHA256` to the printed values.

Cargo's target dir and registry live in Docker volumes (`obscura-mantis-target`, `obscura-mantis-cargo`),
so rebuilds are incremental.
