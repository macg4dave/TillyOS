#!/usr/bin/env bash
set -Eeuo pipefail
trap 'printf "Validation failed at line %s: %s\n" "$LINENO" "$BASH_COMMAND" >&2' ERR
cd "$(dirname "${BASH_SOURCE[0]}")/.."
[[ $# == 1 && -f $1 && $1 == *.img ]] || { echo 'Usage: validate-image.sh /absolute/path/candidate.img' >&2; exit 2; }
[[ $EUID == 0 && ${IMAGEBUILDER_ISOLATED_VM:-} == 1 ]] || { echo 'Validation requires the disposable build VM' >&2; exit 1; }
image=$(realpath "$1")
output=$(dirname "$image")
# shellcheck source=scripts/build-runtime.sh
. scripts/build-runtime.sh
ib_attach "$image"
blockdev --setro "$LOOP_DEVICE"
[[ $(blockdev --getro "$LOOP_DEVICE") == 1 ]]
sgdisk -v "$LOOP_DEVICE"
[[ $(lsblk -nr -o TYPE "$LOOP_DEVICE" | grep -c '^part$') == 4 ]]
for part in 1 2; do
  type=$(cgpt show -i "$part" -t "$LOOP_DEVICE")
  [[ ${type,,} == fe3a2a5d-4f32-41a7-b725-accc3285a309 ]]
  [[ $(cgpt show -i "$part" -s "$LOOP_DEVICE") == 262144 ]]
done
[[ $(cgpt show -i 1 -P "$LOOP_DEVICE") == 10 ]]
[[ $(cgpt show -i 1 -S "$LOOP_DEVICE") == 1 ]]
[[ $(cgpt show -i 2 -P "$LOOP_DEVICE") == 5 ]]
[[ $(blkid -s TYPE -o value "${LOOP_DEVICE}p3") == ext4 ]]
[[ $(blkid -s TYPE -o value "${LOOP_DEVICE}p4") == btrfs ]]
e2fsck -fn "${LOOP_DEVICE}p3"
btrfs check --readonly "${LOOP_DEVICE}p4"
inspect=$(mktemp -d "${IB_BASE}/inspect.XXXXXX")
mkdir "$inspect/root" "$inspect/boot"
ib_mount_readonly_btrfs "${LOOP_DEVICE}p4" "$inspect/root"
mount -o ro,noload "${LOOP_DEVICE}p3" "$inspect/boot"
root=$inspect/root
boot=$inspect/boot
test "$(cat "$root/.imagebuilder-target")" = 'chromebook_corsola aarch64 trixie'
for tool in install-to-emmc magneton-doctor; do
  test -x "$root/usr/local/lib/magneton-imagebuilder/tools/$tool.sh"
done
test "$(readlink "$root/usr/local/bin/magneton-install")" = ../lib/magneton-imagebuilder/tools/install-to-emmc.sh
test "$(readlink "$root/usr/local/bin/magneton-doctor")" = ../lib/magneton-imagebuilder/tools/magneton-doctor.sh
chroot "$root" /usr/local/bin/magneton-install --help >"$output/installer-help.txt"
chroot "$root" /usr/local/bin/magneton-doctor --help >"$output/doctor-help.txt"
test -s "$boot"/Image-*
test -s "$boot"/initrd.img-*
find "$boot" -name '*mt8186*magneton*.dtb' | grep -q .
packed=("$boot"/vmlinux.kpart-initrd-*)
[[ ${#packed[@]} == 1 && -s ${packed[0]} ]]
bash tools/inspect-kernel.sh "${packed[0]}" "$output"
root_uuid=$(blkid -s PARTUUID -o value "${LOOP_DEVICE}p4")
grep -F "root=PARTUUID=$root_uuid" "$output/kernel-verification.txt"
for part in 1 2; do
  cmp -n "$(stat -c %s "${packed[0]}")" "${packed[0]}" "${LOOP_DEVICE}p$part"
done
for part in 3 4; do
  uuid=$(blkid -s UUID -o value "${LOOP_DEVICE}p$part")
  grep -F "UUID=$uuid" "$root/etc/fstab"
done
for codec in sof-mt8186_rt10 sof-mt8186_rt56; do
  [[ ! -e "$root/usr/share/alsa/ucm2/conf.d/$codec" && ! -L "$root/usr/share/alsa/ucm2/conf.d/$codec" ]]
  [[ -d "$root/usr/share/alsa/ucm2/$codec.off" ]]
done
grep -Fxq 'install snd_sof_mt8186 /bin/false' "$root/etc/modprobe.d/magneton-audio-disabled.conf"
lsinitramfs "$boot"/initrd.img-* >"$output/initramfs-files.txt"
grep -Fxq 'etc/modprobe.d/magneton-audio-disabled.conf' "$output/initramfs-files.txt"
dpkg-query --admindir="$root/var/lib/dpkg" -W -f='${binary:Package}\t${Version}\t${db:Status-Abbrev}\n' >"$output/packages.tsv"
for package in git task-xfce-desktop libgl1-mesa-dri firmware-mediatek velvet-tools; do
  grep -E "^${package}(:arm64)?[[:space:]].*[[:space:]]ii " "$output/packages.tsv"
done
sha256sum "$image" >"$output/image.sha256"
umount "$boot" "$root"
ib_detach
rmdir "$boot" "$root" "$inspect"
printf '%s\n' 'PASS: GPT, kernel slots/signature/root reference, DTB presence, filesystems, fstab, packages, disabled UCM.'
printf '%s\n' 'NOT TESTED: physical boot, acceleration, audio safety, installation, update/rollback.'
