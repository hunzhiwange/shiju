FROM node:22-bullseye-slim AS node

# QEMU runs on the native container host. The x86_64 Linux kernel runs inside QEMU.
FROM ubuntu:22.04 AS qemu-host
RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        cloud-image-utils openssh-client ovmf qemu-system-x86 qemu-utils \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /vm

FROM ubuntu:22.04 AS acceptance

# Run headless candidates on the Ubuntu CI baseline without GUI build dependencies.
RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        bubblewrap ca-certificates file git libgcc-s1 libssl3 libstdc++6 procps python3 ripgrep \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 10001 --shell /bin/bash acceptance \
    && install -d -o acceptance -g acceptance /evidence

COPY --from=node /usr/local/bin/node /usr/local/bin/
COPY --from=node /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/npm
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

USER acceptance
WORKDIR /workspace
