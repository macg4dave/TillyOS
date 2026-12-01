#!/usr/bin/env bash
# Non-privileged GPT regression on a private sparse file; no loop or real disk.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
for tool in sgdisk cgpt fdisk; do command -v "$tool" >/dev/null; done
temp=$(mktemp -d)
trap 'rm -r -- "$temp"' EXIT
truncate -s 2G "$temp/disk.img"
# partprobe's kernel reread is covered in the VM. Regular-file tools write the
# real GPT here, but there is no block device whose table needs rereading.
partprobe() { test -f "$1"; }
# shellcheck source=scripts/chromebook-functions.sh
. scripts/chromebook-functions.sh
ib_chromebook_slots "$temp/disk.img" >"$temp/layout.log"
fdisk "$temp/disk.img" <systems/chromebook_corsola/gpt-partitions.txt >>"$temp/layout.log"
sgdisk -v "$temp/disk.img"
for slot in 1 2; do
  type=$(cgpt show -i "$slot" -t "$temp/disk.img")
  printf 'slot_%s_type=%s\n' "$slot" "$type"
  [[ ${type,,} == fe3a2a5d-4f32-41a7-b725-accc3285a309 ]]
  [[ $(cgpt show -i "$slot" -s "$temp/disk.img") == 262144 ]]
done
[[ $(cgpt show -i 1 -b "$temp/disk.img") == 8192 ]]
[[ $(cgpt show -i 2 -b "$temp/disk.img") == 270336 ]]
[[ $(cgpt show -i 1 -P "$temp/disk.img") == 10 ]]
[[ $(cgpt show -i 2 -P "$temp/disk.img") == 5 ]]
[[ $(cgpt show -i 3 -s "$temp/disk.img") == 1048576 ]]
[[ $(cgpt show -i 4 -s "$temp/disk.img") -gt 0 ]]
echo 'PASS: actual Corsola GPT types, starts, sizes and priorities on a private sparse file.'
