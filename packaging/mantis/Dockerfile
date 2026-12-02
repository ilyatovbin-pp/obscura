# Builds Mantis's Obscura fork (render + stealth) for the worker image, on the same glibc (Ubuntu 22.04).
# Native build only: V8 snapshots are architecture-specific (upstream release.yml builds natively too).
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential curl git pkg-config cmake clang libclang-dev llvm-dev python3 ca-certificates && \
    rm -rf /var/lib/apt/lists/*
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
ENV PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/target
WORKDIR /src
COPY build-in-container.sh /usr/local/bin/build-obscura
RUN chmod +x /usr/local/bin/build-obscura
CMD ["build-obscura"]
