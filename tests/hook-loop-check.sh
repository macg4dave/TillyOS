#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
temp=$(mktemp -d)
trap 'rm -r -- "$temp"' EXIT
mkdir "$temp/bin"
cat >"$temp/bin/mock" <<'MOCK'
#!/usr/bin/env bash
printf '%s %s\n' "${0##*/}" "$*" >>"$LOG"
case "${0##*/}" in
  blkid) echo test-uuid ;;
  ls) echo /boot/Image-test ;;
esac
MOCK
chmod +x "$temp/bin/mock"
for tool in blkid sed mv dd ls; do ln -s mock "$temp/bin/$tool"; done
export LOG="$temp/log"
for board in aarch64_mbr_uefi snapdragon_835 snapdragon_7c_woa; do
  : >"$LOG"
  PATH="$temp/bin:$PATH" LOOP_DEVICE=/dev/loop17 bash "systems/$board/grubconfig.sh"
  grep -Fxq 'blkid -s UUID -o value /dev/loop17p2' "$LOG"
  grep -Fxq 'blkid -s UUID -o value /dev/loop17p3' "$LOG"
  : >"$LOG"
  if env -u LOOP_DEVICE PATH="$temp/bin:$PATH" bash "systems/$board/grubconfig.sh" 2>/dev/null; then exit 1; fi
  [[ ! -s $LOG ]]
done
: >"$LOG"
PATH="$temp/bin:$PATH" LOOP_DEVICE=/dev/loop17 bash systems/bpi_f3/finalize-chroot.sh
grep -Fq 'of=/dev/loop17' "$LOG"
echo 'PASS: non-Corsola GRUB/header hooks use allocated loop; missing target stops before writes.'
