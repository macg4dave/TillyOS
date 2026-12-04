#!/bin/sh
# Build a TillyOS test image incrementally from this checkout.
#
# Usage, from the checkout root (Linux, or Git Bash on Windows with Docker):
#   sh tools/test-image.sh            # or: make test-image
#
# For testing only. It builds the working tree as it is, uncommitted edits
# included, and keeps every Cargo target directory between runs, so only what
# changed is recompiled. Releases use tools/release.sh, which always builds
# from a clean clone (docs/RELEASING.md).
#
# Steps, the same as a release otherwise:
#   1. TillyOS, application and ShellMate packages, cross-built for ARM64 on
#      the engine's own architecture (build/target-package-*).
#   2. The installer image with its structural validation, in the ARM64
#      development container. Its Cargo output goes to build/target-arm64,
#      kept apart from build/target, which native `make docker-test` uses.
#
# Output: build/images/tillyos-test; the previous one is kept as
# build/images/tillyos-test-previous. Test images include the TILLYOSLOG log
# partition (DEBUGVOL in the Makefile).
set -eu

fail() {
    printf 'test-image: %s\n' "$*" >&2
    exit 1
}
log() { printf '==> %s\n' "$*"; }

root=$(git rev-parse --show-toplevel)
cd "$root"
# Docker on Windows needs Windows paths; Git Bash must not rewrite them.
export MSYS_NO_PATHCONV=1
host_path() { (cd "$1" && { pwd -W 2>/dev/null || pwd; }); }
command -v docker >/dev/null 2>&1 || fail "docker is not installed"

state=$(git describe --always --dirty)
log "Test image from $state (working tree, incremental)"
mkdir -p build/cargo build/images

# Layer-cached: quick unless docker/Dockerfile or the tool list changed. The
# ARM64 image gets its own tag so a native magneton-dev:trixie for tests and
# this one do not replace each other.
log "Container images"
docker build -q --target cross-package -f docker/Dockerfile -t tillyos-cross-package:trixie . >/dev/null
docker build -q --platform linux/arm64 --target dev -f docker/Dockerfile -t magneton-dev-arm64:trixie . >/dev/null

repo_host=$(host_path "$root")

log "Packages (incremental)"
docker run --rm --init --security-opt no-new-privileges:true --cap-drop ALL \
    -v "$repo_host:/tmp/source" -w /tmp/source \
    -e CARGO_HOME=/tmp/source/build/cargo -e PACKAGE_ARCH=arm64 \
    tillyos-cross-package:trixie sh tools/package-build.sh

output=build/images/tillyos-test
if [ -e "$output" ]; then
    rm -rf "$output-previous"
    mv "$output" "$output-previous"
fi

log "Installer image (incremental)"
docker run --rm --init --platform linux/arm64 \
    -v "$repo_host:/workspace" -w /workspace \
    -e CARGO_TARGET_DIR=/workspace/build/target-arm64 \
    magneton-dev-arm64:trixie make installer-build OUTPUT="$output"

image=tillyos-magneton-debian13-dvd-installer-arm64.img
[ -f "$output/$image" ] || fail "the build produced no $image"
(cd "$output" && sha256sum --check --quiet SHA256SUMS) || fail "build checksums do not match"
printf '%s\n' "$state" >"$output/SOURCE"
log "Test image ready: $root/$output/$image ($state)"
