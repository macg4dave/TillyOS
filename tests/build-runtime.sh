#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
repo=$PWD
temp=$(mktemp -d)
trap 'rm -r -- "$temp"' EXIT
mkdir "$temp/bin"
cat >"$temp/bin/mock" <<'MOCK'
#!/usr/bin/env bash
printf '%s %s\n' "${0##*/}" "$*" >>"$LOG"
case "${0##*/}" in
  losetup)
    [[ ${FAIL_ATTACH:-0} == 0 ]] || exit 7
    [[ $1 == -d ]] || echo /dev/loop17
    ;;
  mount) [[ ${FAIL_MOUNT:-0} == 0 ]] || exit 8 ;;
  umount) [[ ${FAIL_UNMOUNT:-0} == 0 ]] || exit 9 ;;
esac
MOCK
chmod +x "$temp/bin/mock"
for tool in mount umount losetup; do ln -s mock "$temp/bin/$tool"; done
export PATH="$temp/bin:$PATH" LOG="$temp/log" RUNTIME="$repo/scripts/build-runtime.sh" IB_BASE="$temp"
unset BUILD_ROOT DOWNLOAD_DIR OFFLINE_DIR IMAGE_DIR MOUNT_POINT
run() {
  local expected=$1 status=0
  shift
  : >"$LOG"
  bash -c '. "$RUNTIME"; ib_partition_nodes() { :; }; eval "$1"' runtime "$*" || status=$?
  [[ $status == "$expected" ]] || { echo "Expected $expected, got $status" >&2; exit 1; }
}
run 0 'ib_attach /virtual/image; mount src /owned/a; mount src /owned/b'
tail -n 3 "$LOG" >"$temp/actual"
printf '%s\n' 'umount -- /owned/b' 'umount -- /owned/a' 'losetup -d /dev/loop17' >"$temp/expected"
diff -u "$temp/expected" "$temp/actual"
run 42 'mount src /owned/a; exit 42'
grep -Fxq 'umount -- /owned/a' "$LOG"
FAIL_ATTACH=1 run 7 'ib_attach /virtual/image; mount src /never'
if grep -q '^mount ' "$LOG"; then exit 1; fi
FAIL_MOUNT=1 run 8 'ib_attach /virtual/image; mount src /never'
if grep -q '^umount ' "$LOG"; then exit 1; fi
grep -Fxq 'losetup -d /dev/loop17' "$LOG"
FAIL_UNMOUNT=1 run 1 'ib_attach /virtual/image; mount src /owned/a'
if grep -q '^losetup -d' "$LOG"; then exit 1; fi
run 143 'mount src /owned/a; kill -TERM $$'
grep -Fxq 'umount -- /owned/a' "$LOG"
run 0 'ib_attach /virtual/image; mount src /owned/a; umount /owned/a; ib_detach'
[[ $(grep -c '^umount ' "$LOG") == 1 ]]
[[ $(grep -c '^losetup -d ' "$LOG") == 1 ]]
BUILD_ROOT=/ run 1 ':'
ln -s / "$temp/outside"
IMAGE_DIR="$temp/outside/output" run 1 ':'
run 0 'ib_mount_readonly_btrfs /virtual/root /owned/root'
grep -Fxq 'mount -o ro,rescue=nologreplay /virtual/root /owned/root' "$LOG"
echo 'PASS: lifecycle success/failure, attach/mount/unmount failure, TERM, no double cleanup, paths and no log replay (10 cases).'
