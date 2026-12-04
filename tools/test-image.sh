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
# Output is live on the terminal: timestamped steps, full Docker and Cargo
# progress, and a heartbeat every HEARTBEAT seconds (default 60) with the
# container's CPU and memory. The heartbeat warns when Docker stops answering.
#
# Output: build/images/tillyos-test, replacing the previous image once the new
# one is built and checked. Test images include the TILLYOSLOG log
# partition (DEBUGVOL in the Makefile).
set -eu

started=$(date +%s)
stamp() {
    elapsed=$(($(date +%s) - started))
    printf '[%s +%02d:%02d]' "$(date +%H:%M:%S)" $((elapsed / 60)) $((elapsed % 60))
}
log() { printf '\n%s ==> %s\n' "$(stamp)" "$*"; }
fail() {
    printf '%s test-image: %s\n' "$(stamp)" "$*" >&2
    exit 1
}

root=$(git rev-parse --show-toplevel)
cd "$root"
# Docker on Windows needs Windows paths; Git Bash must not rewrite them.
export MSYS_NO_PATHCONV=1
host_path() { (cd "$1" && { pwd -W 2>/dev/null || pwd; }); }
command -v docker >/dev/null 2>&1 || fail "docker is not installed"
heartbeat_every=${HEARTBEAT:-60}

# Run a named container in the foreground while a background loop reports
# that it is alive. `docker stats` timing out means the engine is hung (as
# Docker Desktop did on 2026-12-04, silently, for over an hour).
run_watched() {
    name=$1
    shift
    docker rm -f "$name" >/dev/null 2>&1 || true
    (
        while sleep "$heartbeat_every"; do
            if usage=$(timeout 20 docker stats --no-stream \
                --format '{{.CPUPerc}} CPU, {{.MemUsage}}' "$name" 2>/dev/null); then
                printf '%s ... %s still running: %s\n' "$(stamp)" "$name" "$usage"
            elif timeout 20 docker version >/dev/null 2>&1; then
                printf '%s ... %s is starting (no container yet)\n' "$(stamp)" "$name"
            else
                printf '%s !!! WARNING: Docker is not responding. Restart Docker Desktop and run again.\n' "$(stamp)"
            fi
        done
    ) &
    watcher=$!
    status=0
    docker run --name "$name" "$@" || status=$?
    kill "$watcher" 2>/dev/null || true
    wait "$watcher" 2>/dev/null || true
    return "$status"
}

state=$(git describe --always --dirty)
log "Test image from $state (working tree, incremental)"
timeout 20 docker version --format 'Docker engine {{.Server.Version}} ({{.Server.Arch}})' ||
    fail "Docker is not responding; start or restart Docker Desktop"
mkdir -p build/cargo build/images build/downloads

# Layer-cached: quick unless docker/Dockerfile or the tool list changed. The
# ARM64 image gets its own tag so a native magneton-dev:trixie for tests and
# this one do not replace each other.
log "Container images"
docker build --progress=plain --target cross-package -f docker/Dockerfile -t tillyos-cross-package:trixie .
docker build --progress=plain --platform linux/arm64 --target dev -f docker/Dockerfile -t magneton-dev-arm64:trixie .

repo_host=$(host_path "$root")

log "Packages (incremental, cross-built for ARM64)"
run_watched tillyos-test-packages --rm --init \
    --security-opt no-new-privileges:true --cap-drop ALL \
    -v "$repo_host:/tmp/source" -w /tmp/source \
    -e CARGO_HOME=/tmp/source/build/cargo -e PACKAGE_ARCH=arm64 \
    tillyos-cross-package:trixie sh tools/package-build.sh

output=build/images/tillyos-test
# Work directories left by interrupted builds (one test build runs at a time:
# run_watched replaces a container of the same name).
rm -rf build/images/.tillyos-test-* build/images/.installer-pending-* build/downloads/.dvd-tree-*
stage=$(mktemp -d build/images/.tillyos-test-XXXXXX)
trap 'rm -rf "$stage"' EXIT
# The bind-mounted build directory can be owned by a different host UID.
chmod 1777 "$stage"
candidate=$stage/candidate

log "Installer image (incremental, ARM64 emulation: about 20 minutes)"
run_watched tillyos-test-image --rm --init --platform linux/arm64 \
    -v "$repo_host:/workspace" -w /workspace \
    -e CARGO_TARGET_DIR=/workspace/build/target-arm64 \
    magneton-dev-arm64:trixie make installer-build OUTPUT="$candidate" \
    TILLYOS='cargo run --locked --release --bin tillyos --'

image=tillyos-magneton-debian13-dvd-installer-arm64.img
[ -f "$candidate/$image" ] || fail "the build produced no $image"
(cd "$candidate" && sha256sum --check --quiet SHA256SUMS) || fail "build checksums do not match"
printf '%s\n' "$state" >"$candidate/SOURCE"
# Only the newest image is kept: the old one goes once its replacement is
# built and checked (a failed build leaves the old one in place).
rm -rf "$output" "$output-previous"
mv "$candidate" "$output"
log "Test image ready: $root/$output/$image ($state)"
cat "$output/SHA256SUMS"
