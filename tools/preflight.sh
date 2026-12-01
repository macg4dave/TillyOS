#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
case "${1:-}" in
  --dev) native=0 ;;
  '') native=1 ;;
  *) echo 'Usage: preflight.sh [--dev]' >&2; exit 2 ;;
esac
for tool in bash make git python3 shellcheck; do
  command -v "$tool" >/dev/null || { echo "Missing dependency: $tool" >&2; exit 1; }
done
if (( native )); then
  [[ $(uname -m) == aarch64 ]] || { echo 'Image construction requires native aarch64 VM' >&2; exit 1; }
  grep -Eq '^CPU architecture[[:space:]]*:[[:space:]]*8$' /proc/cpuinfo || {
    echo 'AArch64 user emulation is insufficient: use an ARM64 kernel/VM.' >&2; exit 1;
  }
  [[ ${IMAGEBUILDER_ISOLATED_VM:-} == 1 && $EUID == 0 ]] || {
    echo 'Use root only in a disposable VM; set IMAGEBUILDER_ISOLATED_VM=1 after verifying isolation.' >&2; exit 1;
  }
  for tool in debootstrap cgpt vbutil_kernel rsync losetup mount umount sgdisk fdisk partprobe mkfs.ext4 mkfs.btrfs blkid zstd dtc fdtget dumpimage lsinitramfs sha256sum curl flock; do
    command -v "$tool" >/dev/null || { echo "Missing dependency: $tool" >&2; exit 1; }
  done
  base=${IB_BASE:-/compile/local}
  [[ -d "$base" && ! -L "$base" ]] || { echo 'Create IB_BASE on the disposable VM disk first' >&2; exit 1; }
  available=$(df -PB1 "$base" | awk 'NR==2 {print $4}')
  (( available >= ${IB_MIN_FREE_BYTES:-12000000000} )) || { echo "Insufficient storage: $available bytes free" >&2; exit 1; }
  losetup --find >/dev/null
  # Probe actual loop+mount capability using only an owned temporary file.
  probe=$(mktemp -d "$base/preflight.XXXXXX")
  loop=
  cleanup() {
    local status=$?
    trap - EXIT
    if mountpoint -q "$probe/mnt"; then umount "$probe/mnt" || exit 1; fi
    if [[ -n "$loop" ]]; then losetup -d "$loop" || exit 1; fi
    rm -r -- "$probe"
    exit "$status"
  }
  trap cleanup EXIT
  truncate -s 32M "$probe/disk"
  loop=$(losetup --find --show "$probe/disk")
  mkfs.ext4 -q "$loop"
  mkdir "$probe/mnt"
  mount "$loop" "$probe/mnt"
  umount "$probe/mnt"
  losetup -d "$loop"
  loop=
fi
printf 'PASS: preflight architecture=%s native_disk_probe=%s\n' "$(uname -m)" "$native"
