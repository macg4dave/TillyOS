# shellcheck shell=bash
# Shared Depthcharge layout and ARM64 kernel packaging; caller owns the target.
ib_confirm_backup() {
  local answer
  IFS= read -r -p 'Type IHAVEABACKUP to continue: ' answer || return
  [[ "$answer" == IHAVEABACKUP ]]
}

ib_assert_unused() {
  local disk=$1 node holder mounts pids pid nodes
  mounts=$(lsblk -nr -o MOUNTPOINTS "$disk") || return
  [[ -z ${mounts//[[:space:]]/} ]] || { echo "Target is mounted or swap-active: $disk" >&2; return 1; }
  nodes=$(lsblk -nrpo NAME "$disk") || return
  [[ -n "$nodes" ]] || return 1
  while IFS= read -r node; do
    for holder in /sys/class/block/"${node##*/}"/holders/*; do
      [[ ! -e "$holder" ]] || { echo "Target has an active holder: $node -> ${holder##*/}" >&2; return 1; }
    done
    if pids=$(fuser "$node" 2>/dev/null); then
      for pid in $pids; do
        [[ "$pid" == "$$" || "$pid" == "$BASHPID" ]] || { echo "Target is open by process $pid: $node" >&2; return 1; }
      done
    else
      [[ $? == 1 ]] || { echo "Cannot establish open-device state: $node" >&2; return 1; }
    fi
  done <<<"$nodes"
}

ib_corsola_gpt() {
  local disk=$1 sectors=$2 last
  [[ "$sectors" =~ ^[0-9]+$ && "$sectors" -gt 1583104 ]] || return 1
  # Construct the complete GPT before the single authoritative kernel reread.
  # The caller holds the whole-device flock, as used by systemd-udevd.
  last=$(( sectors / 2048 * 2048 - 2049 ))
  sgdisk --clear --disk-guid=R \
    --new=1:8192:+128M --typecode=1:7f00 --change-name=1:KernelA \
    --new=2:270336:+128M --typecode=2:7f00 --change-name=2:KernelB \
    --new=3:532480:+512M --typecode=3:8300 --attributes=3:set:2 \
    --new=4:1581056:"$last" --typecode=4:8300 "$disk" || return
  cgpt add -i 1 -S 1 -T 2 -P 10 "$disk" || return
  cgpt add -i 2 -S 0 -T 2 -P 5 "$disk" || return
}

ib_corsola_layout() {
  local disk=$1 part start size actual expected
  ib_assert_unused "$disk" || return
  ib_corsola_gpt "$disk" "$(blockdev --getsz "$disk")" || return
  if ! blockdev --rereadpt "$disk"; then
    echo 'Kernel rejected the new partition table. STOP: no filesystems will be formatted. Close target users and diagnose from external media; do not repeat installation blindly.' >&2
    return 1
  fi
  if [[ -S /run/udev/control ]]; then udevadm settle --timeout=30 || return; fi
  # Check actual kernel geometry, not just GPT bytes or stale /dev names.
  [[ $(find /sys/class/block/"${disk##*/}"/ -maxdepth 2 -name partition | wc -l) == 4 ]] || return 1
  if [[ "$disk" == /dev/loop* ]]; then ib_partition_nodes "$disk" || return; fi
  for part in 1 2 3 4; do
    start=$(cgpt show -i "$part" -b "$disk") || return
    size=$(cgpt show -i "$part" -s "$disk") || return
    read -r actual </sys/class/block/"${disk##*/}p$part"/start || return
    [[ "$actual" == "$start" ]] || { echo "Stale kernel partition start: ${disk}p$part" >&2; return 1; }
    read -r actual </sys/class/block/"${disk##*/}p$part"/size || return
    [[ "$actual" == "$size" ]] || { echo "Stale kernel partition size: ${disk}p$part" >&2; return 1; }
    read -r expected </sys/class/block/"${disk##*/}p$part"/dev || return
    IFS=: read -r start size <<<"$expected"
    printf -v expected '%x:%x' "$start" "$size"
    [[ -b ${disk}p$part && $(stat -c '%t:%T' "${disk}p$part") == "$expected" ]] || return 1
  done
}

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
