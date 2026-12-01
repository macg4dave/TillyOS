# syntax=docker/dockerfile:1
FROM debian:13-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS dev-base
COPY tools/build-packages.txt /usr/local/share/imagebuilder/build-packages.txt
RUN --mount=type=cache,target=/var/cache/apt,sharing=locked \
    --mount=type=cache,target=/var/lib/apt/lists,sharing=locked \
    rm -f /etc/apt/apt.conf.d/docker-clean && apt-get update && \
    xargs apt-get install -y --no-install-recommends </usr/local/share/imagebuilder/build-packages.txt && \
    dpkg-query -W >/usr/local/share/imagebuilder/host-packages.tsv && \
    useradd --create-home --uid 1000 developer && \
    mkdir -p /workspace /home/developer/.cache/imagebuilder && \
    chown -R developer:developer /workspace /home/developer
WORKDIR /workspace
USER developer
CMD ["make", "test"]

FROM dev-base AS vm
USER root
RUN --mount=type=cache,target=/var/cache/apt,sharing=locked \
    --mount=type=cache,target=/var/lib/apt/lists,sharing=locked \
    apt-get update && apt-get install -y --no-install-recommends \
      qemu-system-arm qemu-utils qemu-efi-aarch64 cloud-image-utils openssh-client && \
    mkdir /vm && chown developer:developer /vm
USER developer
CMD ["bash", "tools/local-vm.sh", "boot"]

# Keep the default target identical to the Actions development/build tools image.
FROM dev-base AS dev
