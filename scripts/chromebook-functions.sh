# shellcheck shell=bash
# Shared Depthcharge layout and ARM64 kernel packaging; caller owns the target.
ib_chromebook_slots() {
  local disk=$1 legacy=${2:-false}
  sgdisk -Z "$disk"
  partprobe "$disk"
  sgdisk -C -e -G "$disk"
  partprobe "$disk"
  cgpt create "$disk"
  partprobe "$disk"
  if [[ "$legacy" == true ]]; then
    cgpt add -i 1 -t kernel -b 8192 -s 65536 -l KernelA -S 1 -T 2 -P 10 "$disk"
    cgpt add -i 2 -t kernel -b 73728 -s 65536 -l KernelB -S 0 -T 2 -P 5 "$disk"
  else
    cgpt add -i 1 -t kernel -b 8192 -s 262144 -l KernelA -S 1 -T 2 -P 10 "$disk"
    cgpt add -i 2 -t kernel -b 270336 -s 262144 -l KernelB -S 0 -T 2 -P 5 "$disk"
  fi
}
ib_chromebook_kernel() {
  local root=$1 disk=$2 rootpart=$3 packed root_uuid
  local kernels=("$root"/boot/Image-*)
  [[ ${#kernels[@]} == 1 && -f ${kernels[0]} && -b $disk ]]
  KERNEL_VERSION=${kernels[0]##*/Image-}
  root_uuid=$(blkid -s PARTUUID -o value "${disk}p${rootpart}")
  [[ -n "$root_uuid" ]]
  chroot "$root" env NO_FLASH=1 CUSTOM_ROOT_PARAMETER="root=PARTUUID=$root_uuid" vtbuild "$KERNEL_VERSION"
  packed="$root/boot/vmlinux.kpart-initrd-${KERNEL_VERSION}"
  [[ -s "$packed" ]]
  vbutil_kernel --verify "$packed" --signpubkey /usr/share/vboot/devkeys/kernel_subkey.vbpubk --verbose
  for slot in 1 2; do
    [[ $(stat -c %s "$packed") -le $(blockdev --getsize64 "${disk}p$slot") ]]
    dd if="$packed" of="${disk}p$slot" conv=fsync status=progress
    cmp -n "$(stat -c %s "$packed")" "$packed" "${disk}p$slot"
  done
}
