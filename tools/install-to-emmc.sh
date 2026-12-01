#!/usr/bin/env bash
# Derived from the upstream vtinstall flow, using shared layout/kernel helpers.
# No firmware changes. --check is read-only; physical --install prompts exactly.
set -euo pipefail
cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.."
# shellcheck source=scripts/board-functions.sh
. scripts/board-functions.sh
fail() { echo "Installation stopped: $*" >&2; exit 1; }
usage() {
  cat <<'HELP'
Usage: magneton-install --help
       sudo magneton-install --check /dev/mmcblkN
       sudo magneton-install --install /dev/mmcblkN

Install this Magneton system onto a positively identified internal eMMC.
--check is read-only. --install erases ChromeOS and ALL target data.
Boot external Debian first. Have verified backups, recovery media, AC power
and a working external rescue boot. Use a text console; close desktop disk
utilities, unmount target partitions and disable target swap yourself.
Never select the running root/boot device, boot0/boot1, rpmb or a partition.
No firmware settings are changed. No target is selected automatically.
If interrupted: keep external media, inspect mounts/holders and the error;
do not try booting a partially installed target or blindly repeat installation.
HELP
}
[[ ${1:-} != --help && ${1:-} != -h ]] || { usage; exit 0; }
mode=${1:-}
target=${2:-}
source_root=/
case "$mode" in
  --check|--install)
    [[ $# == 2 && "$target" =~ ^/dev/mmcblk[0-9]+$ && -b $target && ! -L $target ]] || { usage >&2; exit 2; }
    [[ $EUID == 0 ]] || fail "Use sudo for complete target checks."
    [[ -r /proc/device-tree/compatible ]] || fail "Device tree is unavailable; run natively on Magneton."
    tr '\0' '\n' </proc/device-tree/compatible | ib_is_magneton_compatible || fail 'This board is not positively identified as Magneton.'
    [[ $(cat "/sys/class/block/${target##*/}/device/type") == MMC ]] || fail "Target is not MMC storage."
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
[[ -r ${source_root%/}/.imagebuilder-target && $(cat "${source_root%/}/.imagebuilder-target") == 'chromebook_corsola aarch64 trixie' ]] || fail 'Source system is not the supported Corsola/Trixie image.'
. scripts/chromebook-functions.sh
for tool in lsblk findmnt blockdev flock fuser sgdisk cgpt udevadm mkfs.ext4 mkfs.btrfs rsync blkid chroot vbutil_kernel; do
  command -v "$tool" >/dev/null || fail "Missing prerequisite: $tool. Install the documented dependency inventory."
done
if [[ $mode != --test-image ]]; then
  target_id=$(lsblk -dnro MAJ:MIN "$target")
  for mountpoint in / /boot; do
    source_id=$(findmnt -nro MAJ:MIN "$mountpoint") || fail "Cannot identify active $mountpoint storage."
    source=$(readlink -f "/dev/block/$source_id")
    [[ -b $source ]] || fail "Cannot resolve active $mountpoint device."
    ancestors=$(lsblk -snro MAJ:MIN "$source") || fail "Cannot inspect $mountpoint ancestry."
    if grep -Fxq "$target_id" <<<"$ancestors"; then fail "Running $mountpoint is on the target. Boot external rescue media first."; fi
  done
  echo "Target: $target"
  echo "Capacity: $(blockdev --getsize64 "$target") bytes"
  echo 'Current layout and mount/swap state:'
  lsblk -o NAME,SIZE,TYPE,FSTYPE,MOUNTPOINTS "$target"
  echo 'Running root and boot: verified NOT on target.'
  ib_assert_unused "$target" || fail 'Target is in use. Close applications, unmount its partitions and release holders/swap; nothing has been written.'
  echo 'Target mount/holder/open-device checks: clear.'
  (( $(blockdev --getsize64 "$target") >= 16000000000 )) || fail 'Target is smaller than 16 GB.'
  if [[ $mode == --check ]]; then echo 'PASS: read-only target checks; no writes performed.'; exit 0; fi
  udevadm control --ping || fail 'A working udev daemon is required for physical installation.'
  echo 'WARNING: ChromeOS and ALL existing target data will be erased.'
  echo 'Backups, recovery media and persistent rescue boot must already be verified.'
  ib_confirm_backup || fail 'Confirmation did not match; nothing was written.'
fi
[[ $EUID == 0 ]]
# A private base on the running system contains only empty mount directories.
export IB_BASE
IB_BASE=$(mktemp -d /tmp/magneton-install.XXXXXX)
unset BUILD_ROOT DOWNLOAD_DIR OFFLINE_DIR IMAGE_DIR MOUNT_POINT
# shellcheck source=scripts/build-runtime.sh
. scripts/build-runtime.sh
trap 'echo "Installation interrupted. Keep external rescue media; the target may be incomplete." >&2; exit 130' INT
trap 'echo "Installation terminated. Keep external rescue media; the target may be incomplete." >&2; exit 143' TERM
trap 'echo "Terminal disconnected. Keep external rescue media; the target may be incomplete." >&2; exit 129' HUP
# shellcheck source=scripts/chromebook-functions.sh
. scripts/chromebook-functions.sh
if [[ $mode == --test-image ]]; then
  ib_attach "$target"
  target=$LOOP_DEVICE
fi
# Target-specific, temporary UDisks exclusion; no global service shutdown.
rule=
rule_owned=0
ib_cleanup_extra() {
  if [[ $rule_owned == 1 ]]; then
    rm -- "$rule"
    udevadm control --reload-rules
  fi
}
if [[ $mode != --test-image ]]; then
  rule="/run/udev/rules.d/99-magneton-install-${target##*/}.rules"
  mkdir -p /run/udev/rules.d
  [[ ! -e $rule ]] || fail 'An earlier installer rule remains. Inspect the interrupted installation before continuing.'
  (set -o noclobber; printf 'SUBSYSTEM=="block", KERNEL=="%s", ENV{UDISKS_IGNORE}="1", ENV{UDISKS_AUTO}="0"\n' "${target##*/}" "${target##*/}p*" >"$rule")
  rule_owned=1
  udevadm control --reload-rules
  udevadm trigger --action=change --subsystem-match=block --sysname-match="${target##*/}*"
  udevadm settle --timeout=30
fi
exec 9<>"$target"
flock -n 9 || fail 'Another process owns the target device lock.'
ib_assert_unused "$target" || fail 'Target became busy; nothing has been written.'
trap 'echo "Installation failed at line $LINENO. Target may be incomplete. Keep external rescue media; inspect mounts/holders and logs before any further attempt." >&2' ERR
echo '[1/5] Write complete GPT and verify kernel geometry before formatting'
ib_corsola_layout "$target"
echo '[2/5] Create fresh boot/root filesystems'
mkfs.ext4 -F -O ^has_journal -m 0 -L bootemmc "${target}p3"
mkfs.btrfs -f -m single -L rootemmc "${target}p4"
mkdir "$IB_BASE/root"
mount -o compress-force=zstd,noatime "${target}p4" "$IB_BASE/root"
mkdir "$IB_BASE/root/boot"
mount "${target}p3" "$IB_BASE/root/boot"
root=$IB_BASE/root
echo '[3/5] Copy system and boot files (may take several minutes)'
rsync --info=progress2 -axADHSX --numeric-ids --exclude='/swap/*' "${source_root%/}/" "$root/"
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
echo '[4/5] Pack target root identity and verify both signed kernel slots'
ib_chromebook_kernel "$root" "$target" 4
echo '[5/5] Flush writes and unmount installed filesystems'
sync
umount "$root/sys" "$root/proc" "$root/dev/pts" "$root/dev" "$root/boot" "$root"
if [[ $mode == --test-image ]]; then ib_detach; fi
rmdir "$root" "$IB_BASE"
echo 'PASS: copied filesystems, fresh UUIDs, packed root reference and both kernel slots verified.'
echo 'Installation complete. Shut down fully, remove the external Debian medium, then boot internal storage.'
echo 'Keep recovery/rescue media. Verify findmnt / and /boot, then cold boot and reboot. This run does not verify hardware features or update/rollback.'
