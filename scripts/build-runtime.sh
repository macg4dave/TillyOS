# shellcheck shell=bash
# Shared lifecycle for full imagebuilder stages. Only for disposable build VMs.
set -Ee -o pipefail
IB_MOUNTS=()
IB_LOOP=
IB_NODES=()
ib_require_vm() {
  [[ $EUID == 0 && ${IMAGEBUILDER_ISOLATED_VM:-} == 1 ]] || {
    echo 'Disk construction requires root inside a verified disposable VM (IMAGEBUILDER_ISOLATED_VM=1).' >&2
    exit 1
  }
}
ib_cleanup() {
  local status=$? i failed=0
  trap - EXIT INT TERM
  for ((i=${#IB_MOUNTS[@]}-1; i>=0; i--)); do
    if ! command umount -- "${IB_MOUNTS[i]}"; then failed=1; fi
  done
  if [[ -n "$IB_LOOP" && "$failed" == 0 ]]; then
    command losetup -d "$IB_LOOP" || failed=1
  fi
  if (( failed == 0 )) && (( ${#IB_NODES[@]} )); then rm -f -- "${IB_NODES[@]}"; fi
  if declare -F ib_cleanup_extra >/dev/null; then ib_cleanup_extra || failed=1; fi
  if (( failed )); then
    echo 'Cleanup incomplete: inspect mounts and loop devices; do not delete build trees.' >&2
    [[ "$status" != 0 ]] || status=1
  fi
  exit "$status"
}
trap ib_cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
mount() {
  command mount "$@"
  IB_MOUNTS+=("${@: -1}")
}
umount() {
  local target i
  for target in "$@"; do
    command umount -- "$target"
    for i in "${!IB_MOUNTS[@]}"; do
      if [[ "${IB_MOUNTS[i]}" == "$target" ]]; then unset 'IB_MOUNTS[i]'; fi
    done
    IB_MOUNTS=("${IB_MOUNTS[@]}")
  done
}
ib_attach() {
  [[ -z "$IB_LOOP" ]] || return 1
  IB_LOOP=$(command losetup --find --show --partscan -- "$1")
  [[ "$IB_LOOP" =~ ^/dev/loop[0-9]+$ ]] || return 1
  export LOOP_DEVICE=$IB_LOOP
  if [[ -S /run/udev/control ]]; then udevadm settle --timeout=30; fi
  ib_partition_nodes "$LOOP_DEVICE"
}
ib_partition_nodes() {
  local disk=${1##*/} entry node major minor expected
  [[ "$1" =~ ^/dev/loop[0-9]+$ ]] || return 1
  for entry in /sys/class/block/"$disk"p[0-9]*; do
    [[ -r "$entry/dev" ]] || continue
    IFS=: read -r major minor <"$entry/dev" || { echo "Partition disappeared during discovery: $entry" >&2; return 1; }
    [[ "$major" =~ ^[0-9]+$ && "$minor" =~ ^[0-9]+$ ]] || return 1
    node=/dev/${entry##*/}
    if [[ ! -e "$node" ]]; then
      # Container /dev does not receive the VM's udev-created nodes.
      mknod "$node" b "$major" "$minor"
      IB_NODES+=("$node")
    fi
    printf -v expected '%x:%x' "$major" "$minor"
    [[ -b "$node" && "$(stat -c '%t:%T' "$node")" == "$expected" ]] || return 1
  done
}
ib_detach() {
  command losetup -d "$IB_LOOP"
  IB_LOOP=
}
ib_package_cache() {
  if [[ -n ${IB_APT_CACHE:-} ]]; then
    ib_check_path "$IB_APT_CACHE"
    mkdir -p "$IB_APT_CACHE/partial" "$1/var/cache/apt/archives"
    mount --bind "$IB_APT_CACHE" "$1/var/cache/apt/archives"
    export IB_KEEP_APT_CACHE=1
  fi
}
ib_mount_readonly_btrfs() {
  mount -o ro,rescue=nologreplay "$1" "$2"
}
export IB_BASE=${IB_BASE:-/compile/local}
[[ "$IB_BASE" = /* && "$IB_BASE" != / && "$IB_BASE" != *[[:space:]]* ]] || {
  echo 'IB_BASE must be an absolute path without whitespace, other than /' >&2; exit 1;
}
export BUILD_ROOT=${BUILD_ROOT:-$IB_BASE/imagebuilder-root}
export DOWNLOAD_DIR=${DOWNLOAD_DIR:-$IB_BASE/imagebuilder-download}
export OFFLINE_DIR=${OFFLINE_DIR:-$IB_BASE/imagebuilder-offline}
export IMAGE_DIR=${IMAGE_DIR:-$IB_BASE/imagebuilder-diskimage}
export MOUNT_POINT=${MOUNT_POINT:-$IB_BASE/imagebuilder-mnt}
ib_check_path() {
  [[ "$1" == "$IB_BASE/"* && "$(realpath -m "$1")" == "$1" ]] || {
    echo "Build path must be canonical, without symlink ancestors, below IB_BASE: $1" >&2
    exit 1
  }
}
for ib_path in "$BUILD_ROOT" "$DOWNLOAD_DIR" "$OFFLINE_DIR" "$IMAGE_DIR" "$MOUNT_POINT"; do
  ib_check_path "$ib_path"
done
