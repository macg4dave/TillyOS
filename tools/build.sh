#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
[[ $# == 0 ]] || { echo 'Usage: tools/build.sh (configuration through documented environment)' >&2; exit 2; }
export IB_BASE=${IB_BASE:-/compile/local}
bash tools/preflight.sh
# shellcheck source=scripts/build-runtime.sh
. scripts/build-runtime.sh
git config --global --add safe.directory "$PWD"
exec 9>"$IB_BASE/.imagebuilder.lock"
flock -n 9 || { echo 'Another build owns this workspace' >&2; exit 1; }
bash tests/installer-disks.sh
export IMAGE_DIR=${IMAGE_DIR:-$IB_BASE/imagebuilder-diskimage}
ib_check_path "$IMAGE_DIR"
source_hash=$({ git ls-files -s scripts systems/chromebook_corsola files; git diff --binary HEAD -- scripts systems/chromebook_corsola files; } | sha256sum | cut -d' ' -f1)
export BUILD_ROOT_CACHE="$IB_BASE/cache-$source_hash"
export IB_APT_CACHE="$IB_BASE/package-cache"
mkdir -p "$IMAGE_DIR"
report="$IMAGE_DIR/build-report.txt"
{
  git rev-parse HEAD
  git status --porcelain
  uname -m
  cat /etc/os-release
  echo "cache_source_sha256=$source_hash"
  cat systems/chromebook_corsola/kernel.lock
  cat systems/chromebook_corsola/packages.lock
  df -h "$IB_BASE"
  lsblk
} >"$report"
dpkg-query -W >"$IMAGE_DIR/host-packages.tsv"
for stage in get-files create-fs create-image; do
  bash "scripts/$stage.sh" chromebook_corsola aarch64 trixie 2>&1 | tee "$IMAGE_DIR/$stage.log"
done
sha256sum "$IB_APT_CACHE"/velvet-tools_*.deb >"$IMAGE_DIR/boot-tool-packages.sha256"
image="$IMAGE_DIR/chromebook_corsola-aarch64-trixie.img"
bash tools/validate-image.sh "$image" 2>&1 | tee "$IMAGE_DIR/validation.log"
bash tools/test-install.sh "$image" 2>&1 | tee "$IMAGE_DIR/installer-test.log"
zstd -T2 -6 --keep "$image" -o "$image.zst"
(cd "$IMAGE_DIR"; sha256sum ./*.img ./*.img.zst >SHA256SUMS)
echo 'Image structural validation passed; physical boot/install NOT TESTED.' >>"$report"
