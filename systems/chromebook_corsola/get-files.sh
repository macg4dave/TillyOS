# shellcheck shell=bash
# Sourced by the full get-files stage, with repository root as cwd.
. systems/chromebook_corsola/kernel.lock
archive="${DOWNLOAD_DIR}/kernel-chromebook_corsola-${2}.tar.gz"
if [[ ! -f "$archive" ]]; then
  wget --https-only "https://github.com/hexdump0815/linux-mainline-mediatek-mt81xx-kernel/releases/download/${KERNEL_RELEASE}/${KERNEL_RELEASE}.tar.gz" -O "$archive.partial"
  printf '%s  %s\n' "$KERNEL_SHA256" "$archive.partial" | sha256sum -c -
  mv "$archive.partial" "$archive"
fi
printf '%s  %s\n' "$KERNEL_SHA256" "$archive" | sha256sum -c -
extract=$(mktemp -d "${DOWNLOAD_DIR}/boot.XXXXXX")
tar -xzf "$archive" -C "$extract" boot
shopt -s nullglob
kparts=("$extract"/boot/vmlinux.kpart-*)
[[ ${#kparts[@]} == 1 ]] || { echo 'Expected exactly one kernel partition file' >&2; exit 1; }
mv "${kparts[0]}" "${DOWNLOAD_DIR}/boot-chromebook_corsola-${2}.dd"
rm -r -- "$extract"
