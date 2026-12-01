#!/usr/bin/env bash
# Unprivileged inspection of a packed kernel file, including its embedded DTBs.
set -euo pipefail
# shellcheck source=scripts/board-functions.sh
. "$(dirname "${BASH_SOURCE[0]}")/../scripts/board-functions.sh"
[[ $# == 2 && -f $1 && ! -b $1 ]] || { echo 'Usage: inspect-kernel.sh packed-kernel output-directory' >&2; exit 2; }
packed=$(realpath "$1")
mkdir -p "$2"
output=$(realpath "$2")
temp=$(mktemp -d)
trap 'rm -r -- "$temp"' EXIT
vbutil_kernel --verify "$packed" --signpubkey /usr/share/vboot/devkeys/kernel_subkey.vbpubk --verbose >"$output/kernel-verification.txt"
vbutil_kernel --get-vmlinuz "$packed" --vmlinuz-out "$temp/kernel.itb"
dumpimage -l "$temp/kernel.itb" >"$output/fit-description.txt"
[[ $(fdtget -ts "$temp/kernel.itb" /images/kernel-1 arch) == arm64 ]]
matched=0
index=0
while IFS= read -r node; do
  if [[ $node == fdt-* ]]; then
    description=$(fdtget -ts "$temp/kernel.itb" "/images/$node" description)
    if [[ $description == mt8186-corsola-magneton-* ]]; then
      dumpimage -T flat_dt -p "$index" -o "$temp/board.dtb" "$temp/kernel.itb" >/dev/null
      fdtget -ts "$temp/board.dtb" / compatible | tr ' ' '\n' | ib_is_magneton_compatible
      printf 'verified_embedded_dtb=%s\n' "$description"
      matched=$((matched + 1))
    fi
  fi
  index=$((index + 1))
done < <(fdtget -l "$temp/kernel.itb" /images)
[[ $matched == 3 ]]
sha256sum "$packed" >"$output/packed-kernel.sha256"
echo 'PASS: developer-key signature, ARM64 FIT and all three embedded Magneton DTB variants.'
