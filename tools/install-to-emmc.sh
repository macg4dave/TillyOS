#!/usr/bin/env bash
# Derived from the upstream vtinstall flow, using shared layout/kernel helpers.
# No firmware changes. --check is read-only; physical --install prompts exactly.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=scripts/board-functions.sh
. scripts/board-functions.sh
usage() { echo 'Usage: install-to-emmc.sh --check|--install /dev/mmcblkN'; }
mode=${1:-}
target=${2:-}
source_root=/
case "$mode" in
  --check|--install)
    [[ $# == 2 && "$target" =~ ^/dev/mmcblk[0-9]+$ && -b $target && ! -L $target ]] || { usage >&2; exit 2; }
    [[ -r /proc/device-tree/compatible ]]
    tr '\0' '\n' </proc/device-tree/compatible | ib_is_magneton_compatible
    [[ $(cat "/sys/class/block/${target##*/}/device/type") == MMC ]]
    ;;
  --test-image)
    # Test mode can only allocate a caller-created regular virtual image file.
    [[ $# == 3 && ${IMAGEBUILDER_ISOLATED_VM:-} == 1 && -f $target && ! -L $target ]]
    [[ $target == /* && $target == *.img ]]
    source_root=$3
    [[ $source_root == /* && $source_root != / && -d $source_root/boot ]]
    ;;
  *) usage >&2; exit 2 ;;
esac
[[ $(cat "${source_root%/}/.imagebuilder-target") == 'chromebook_corsola aarch64 trixie' ]]
if [[ $mode != --test-image ]]; then
  # Never infer the internal disk from its ordinal or merely exclude root by text.
  root_source=$(findmnt -nro SOURCE /)
  root_source=${root_source%%\[*}
  boot_source=$(findmnt -nro SOURCE /boot)
  for source in "$root_source" "$boot_source"; do
    [[ -b $source ]]
    [[ $(lsblk -dnro PKNAME "$source") != "${target##*/}" && $source != "$target" ]]
  done
  [[ -z $(lsblk -nr -o MOUNTPOINTS "$target" | tr -d '[:space:]') ]]
  [[ -z $(ls /sys/class/block/"${target##*/}"/holders) ]]
  (( $(blockdev --getsize64 "$target") >= 16000000000 ))
  lsblk -o NAME,SIZE,TYPE,RM,MOUNTPOINTS "$target"
  if [[ $mode == --check ]]; then echo 'PASS: target checks only; no writes performed.'; exit 0; fi
  [[ $EUID == 0 ]]
  echo "This erases $target completely. Recovery, backups and external boot must already be verified."
  read -r -p "Type ERASE $target to continue: " confirmation
  [[ "$confirmation" == "ERASE $target" ]] || exit 1
fi
[[ $EUID == 0 ]]
# A private base on the running system contains only empty mount directories.
export IB_BASE
IB_BASE=$(mktemp -d /tmp/magneton-install.XXXXXX)
unset BUILD_ROOT DOWNLOAD_DIR OFFLINE_DIR IMAGE_DIR MOUNT_POINT
# shellcheck source=scripts/build-runtime.sh
. scripts/build-runtime.sh
# shellcheck source=scripts/chromebook-functions.sh
. scripts/chromebook-functions.sh
if [[ $mode == --test-image ]]; then
  ib_attach "$target"
  target=$LOOP_DEVICE
fi
ib_chromebook_slots "$target"
fdisk "$target" <systems/chromebook_corsola/gpt-partitions.txt
partprobe "$target"
if [[ $mode == --test-image ]]; then ib_partition_nodes "$target"; fi
mkfs.ext4 -O ^has_journal -m 0 -L bootemmc "${target}p3"
mkfs.btrfs -m single -L rootemmc "${target}p4"
mkdir "$IB_BASE/root"
mount -o compress-force=zstd,noatime "${target}p4" "$IB_BASE/root"
mkdir "$IB_BASE/root/boot"
mount "${target}p3" "$IB_BASE/root/boot"
root=$IB_BASE/root
rsync -axADHSX --numeric-ids --exclude='/swap/*' "${source_root%/}/" "$root/"
rsync -axADHSX --numeric-ids "${source_root%/}/boot/" "$root/boot/"
boot_uuid=$(blkid -s UUID -o value "${target}p3")
root_uuid=$(blkid -s UUID -o value "${target}p4")
printf 'UUID=%s /boot ext4 defaults,noatime 0 2\nUUID=%s / btrfs defaults,compress-force=zstd,noatime 0 1\n' "$boot_uuid" "$root_uuid" >"$root/etc/fstab"
mount --bind /dev "$root/dev"
mount --bind /dev/pts "$root/dev/pts"
mount -t proc proc "$root/proc"
mount -t sysfs sysfs "$root/sys"
# Copied packed kernels reference the removable root, not this new target.
rm -f -- "$root"/boot/vmlinux.kpart-initrd-*
ib_chromebook_kernel "$root" "$target" 4
sync
umount "$root/sys" "$root/proc" "$root/dev/pts" "$root/dev" "$root/boot" "$root"
if [[ $mode == --test-image ]]; then ib_detach; fi
rmdir "$root" "$IB_BASE"
echo 'PASS: copied filesystems, fresh UUIDs, packed root reference and both kernel slots verified.'
echo 'Physical cold boot and update/rollback remain unverified. Keep recovery media.'
