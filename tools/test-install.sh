#!/usr/bin/env bash
# Tier 2 only: use a validated source image and a new throwaway target file.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
[[ $# == 1 && -f $1 && $EUID == 0 && ${IMAGEBUILDER_ISOLATED_VM:-} == 1 ]]
source_image=$(realpath "$1")
base=${IB_BASE:-/compile/local}
test_dir=$(mktemp -d "$base/install-test.XXXXXX")
target_image=$test_dir/installed.img
truncate -s 6G "$target_image"
(
  # shellcheck source=scripts/build-runtime.sh
  . scripts/build-runtime.sh
  ib_attach "$source_image"
  blockdev --setro "$LOOP_DEVICE"
  mkdir "$test_dir/source" "$test_dir/source/boot"
  ib_mount_readonly_btrfs "${LOOP_DEVICE}p4" "$test_dir/source"
  mkdir -p "$test_dir/source/boot"
  mount -o ro,noload "${LOOP_DEVICE}p3" "$test_dir/source/boot"
  source_uuid=$(blkid -s UUID -o value "${LOOP_DEVICE}p4")
  echo "$source_uuid" >"$test_dir/source-uuid"
  bash tools/install-to-emmc.sh --test-image "$target_image" "$test_dir/source"
  umount "$test_dir/source/boot" "$test_dir/source"
  ib_detach
)
bash tools/validate-image.sh "$target_image"
(
  # shellcheck source=scripts/build-runtime.sh
  . scripts/build-runtime.sh
  ib_attach "$target_image"
  [[ $(blkid -s UUID -o value "${LOOP_DEVICE}p4") != "$(cat "$test_dir/source-uuid")" ]]
  [[ $(blkid -s LABEL -o value "${LOOP_DEVICE}p4") == rootemmc ]]
  ib_detach
)
cp "$test_dir/kernel-verification.txt" "$(dirname "$source_image")/installer-kernel-verification.txt"
echo 'PASS: installer on throwaway 6 GiB image, distinct filesystem UUID, image validation and both kernel slots.' | tee "$(dirname "$source_image")/installer-validation.txt"
# All loops/mounts have been detached successfully. Retain reports, remove only
# the explicitly created image file and empty private directories.
rm -- "$target_image" "$test_dir/source-uuid" "$test_dir/kernel-verification.txt" "$test_dir/packages.tsv" "$test_dir/image.sha256" "$test_dir/packed-kernel.sha256" "$test_dir/fit-description.txt" "$test_dir/initramfs-files.txt"
rmdir "$test_dir/source/boot" "$test_dir/source" "$test_dir"
