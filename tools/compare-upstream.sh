#!/usr/bin/env bash
# Compare a published upstream image and the already-validated candidate in a VM.
set -Eeuo pipefail
trap 'printf "Comparison failed at line %s: %s\n" "$LINENO" "$BASH_COMMAND" >&2' ERR
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export IB_BASE=${IB_BASE:-/compile/local}
IB_MIN_FREE_BYTES=20000000000 bash tools/preflight.sh
# shellcheck source=scripts/build-runtime.sh
. scripts/build-runtime.sh
# shellcheck source=tools/upstream-baseline.lock
. tools/upstream-baseline.lock
exec 9>"$IB_BASE/.imagebuilder.lock"
flock -n 9
output=$IB_BASE/upstream-comparison
mkdir -p "$output"
archive=$IB_BASE/upstream.img.gz
curl --fail --location --proto '=https' --proto-redir '=https' "$BASELINE_URL" -o "$archive"
printf '%s  %s\n' "$BASELINE_SHA256" "$archive" | sha256sum -c -
gzip -dk "$archive"
candidate=$IB_BASE/reference/$CANDIDATE_IMAGE
zstd -d --keep "$candidate.zst" -o "$candidate"
printf '%s  %s\n' "$CANDIDATE_RAW_SHA256" "$candidate" | sha256sum -c -

inspect() {
  local label=$1 image=$2 folder root boot packed part type
  folder=$output/$label
  mkdir -p "$folder/root" "$folder/boot"
  root=$folder/root
  boot=$folder/boot
  ib_attach "$image"
  blockdev --setro "$LOOP_DEVICE"
  sgdisk -v "$LOOP_DEVICE" >"$folder/gpt-validation.txt"
  cgpt show "$LOOP_DEVICE" >"$folder/gpt.txt"
  [[ $(lsblk -nr -o TYPE "$LOOP_DEVICE" | grep -c '^part$') == 4 ]]
  for part in 1 2; do
    type=$(cgpt show -i "$part" -t "$LOOP_DEVICE")
    [[ ${type,,} == fe3a2a5d-4f32-41a7-b725-accc3285a309 ]]
  done
  [[ $(blkid -s TYPE -o value "${LOOP_DEVICE}p3") == ext4 ]]
  [[ $(blkid -s TYPE -o value "${LOOP_DEVICE}p4") == btrfs ]]
  e2fsck -fn "${LOOP_DEVICE}p3" >"$folder/ext4-check.txt" 2>&1
  btrfs check --readonly "${LOOP_DEVICE}p4" >"$folder/btrfs-check.txt" 2>&1
  packed=$folder/kernel-slot.bin
  dd if="${LOOP_DEVICE}p1" of="$packed" bs=1M status=none
  bash tools/inspect-kernel.sh "$packed" "$folder" >"$folder/kernel-inspection.txt"
  ib_mount_readonly_btrfs "${LOOP_DEVICE}p4" "$root"
  mount -o ro,noload "${LOOP_DEVICE}p3" "$boot"
  cp "$root/etc/os-release" "$folder/os-release.txt"
  cp "$root/etc/fstab" "$folder/fstab.txt"
  dpkg-query --admindir="$root/var/lib/dpkg" -W -f='${binary:Package}\t${Version}\t${db:Status-Abbrev}\n' >"$folder/packages.tsv"
  {
    sha256sum "$image"
    for part in 1 2 3 4; do
      printf 'part_%s_start=%s size=%s\n' "$part" "$(cgpt show -i "$part" -b "$LOOP_DEVICE")" "$(cgpt show -i "$part" -s "$LOOP_DEVICE")"
    done
    for file in "$boot"/Image-*; do printf 'kernel_file=%s\n' "${file##*/}"; done
    for codec in sof-mt8186_rt10 sof-mt8186_rt56; do
      if [[ -d "$root/usr/share/alsa/ucm2/$codec.off" ]]; then
        printf '%s_ucm=disabled\n' "$codec"
      else
        printf '%s_ucm=not-disabled-by-path\n' "$codec"
      fi
    done
    if [[ -f "$root/etc/modprobe.d/magneton-audio-disabled.conf" ]]; then
      cat "$root/etc/modprobe.d/magneton-audio-disabled.conf"
    fi
  } >"$folder/summary.txt"
  umount "$boot" "$root"
  ib_detach
  rm -- "$packed"
  rmdir "$boot" "$root"
}
inspect upstream "$IB_BASE/upstream.img"
inspect candidate "$candidate"
if diff -u "$output/upstream/packages.tsv" "$output/candidate/packages.tsv" >"$output/package-diff.txt"; then
  echo 'Package manifests identical.'
else
  status=$?
  [[ $status == 1 ]]
  echo 'Package differences recorded in package-diff.txt.'
fi
{
  echo 'PASS: published upstream and candidate inspected with identical native VM tools.'
  echo "upstream_url=$BASELINE_URL"
  echo "upstream_compressed_sha256=$BASELINE_SHA256"
  echo "candidate_source_artifact=$CANDIDATE_ARTIFACT"
  echo 'NOT TESTED: physical boot, hardware behaviour, internal recovery, update/rollback.'
  for label in upstream candidate; do
    printf '\n%s\n' "$label"
    cat "$output/$label/summary.txt"
    for package in libgl1-mesa-dri firmware-mediatek velvet-tools git build-essential; do
      awk -F '\t' -v name="$package" '$1==name || $1==name ":arm64" {print; found=1} END {if (!found) print name "\tnot-installed"}' "$output/$label/packages.tsv"
    done
  done
} | tee "$output/comparison.txt"
