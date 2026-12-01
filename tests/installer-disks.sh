#!/usr/bin/env bash
# Disposable VM only: actual kernel/udev/holder regressions on an owned loop.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
. scripts/build-runtime.sh
ib_require_vm
. scripts/chromebook-functions.sh
dir=$(mktemp -d "$IB_BASE/partition-test.XXXXXX")
dm_name=magneton-test-$$
ib_cleanup_extra() {
  if [[ -b /dev/mapper/$dm_name ]]; then dmsetup remove "$dm_name"; fi
}
truncate -s 2G "$dir/disk.img"
ib_attach "$dir/disk.img"
exec 8<>"$LOOP_DEVICE"
flock -n 8
ib_corsola_layout "$LOOP_DEVICE"
[[ $(cgpt show -i 1 -P "$LOOP_DEVICE") == 10 ]]
[[ $(cgpt show -i 2 -P "$LOOP_DEVICE") == 5 ]]
[[ $(cgpt show -i 3 -s "$LOOP_DEVICE") == 1048576 ]]
head_hash() { head -c 1048576 "$dir/disk.img" | sha256sum; }
before=$(head_hash)
mkfs.ext4 -q "${LOOP_DEVICE}p3"
mkdir "$dir/mnt"
mount "${LOOP_DEVICE}p3" "$dir/mnt"
if ib_corsola_layout "$LOOP_DEVICE"; then echo 'Mounted target accepted' >&2; exit 1; fi
[[ $(head_hash) == "$before" ]]
umount "$dir/mnt"
dmsetup create "$dm_name" --table "0 $(blockdev --getsz "${LOOP_DEVICE}p4") linear ${LOOP_DEVICE}p4 0"
if ib_corsola_layout "$LOOP_DEVICE"; then echo 'Partition holder accepted' >&2; exit 1; fi
[[ $(head_hash) == "$before" ]]
dmsetup remove "$dm_name"
# A successful old layout must not mask a failed authoritative kernel reload.
if (
  set -e
  blockdev() { if [[ $1 == --rereadpt ]]; then return 1; else command blockdev "$@"; fi; }
  ib_corsola_layout "$LOOP_DEVICE" || exit 1
  touch "$dir/formatted"
); then echo 'Failed kernel reload accepted' >&2; exit 1; fi
[[ ! -e $dir/formatted ]]
# Recreating a complete layout succeeds without a reboot or delayed retry.
ib_corsola_layout "$LOOP_DEVICE"
mkfs.ext4 -F -q "${LOOP_DEVICE}p3"
mkfs.btrfs -f -q "${LOOP_DEVICE}p4"
uuid=$(blkid -s UUID -o value "${LOOP_DEVICE}p4")
ib_corsola_layout "$LOOP_DEVICE"
mkfs.btrfs -f -q "${LOOP_DEVICE}p4"
[[ $(blkid -s UUID -o value "${LOOP_DEVICE}p4") != "$uuid" ]]
exec 8>&-
ib_detach
rm -- "$dir/disk.img"
rmdir "$dir/mnt" "$dir"
echo 'PASS: complete GPT/kernel geometry, mounted-partition and holder rejection, reload failure stops formatting, planned reinstall with fresh identities.'
