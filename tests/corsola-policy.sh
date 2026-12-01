#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
repo=$PWD
temp=$(mktemp -d)
trap 'rm -r -- "$temp"' EXIT
mkdir -p "$temp/root/etc/X11/xorg.conf.d.samples" "$temp/root/etc/X11/xorg.conf.d"
for sample in 11-modesetting 13-panfrost-swapped-dri-nodes 31-monitor 51-touchpad; do
  touch "$temp/root/etc/X11/xorg.conf.d.samples/$sample.conf"
done
mkdir -p "$temp/root/usr/share/alsa/ucm2/conf.d"
for codec in sof-mt8186_rt10 sof-mt8186_rt56; do
  mkdir "$temp/root/usr/share/alsa/ucm2/$codec"
  ln -s "/usr/share/alsa/ucm2/$codec" "$temp/root/usr/share/alsa/ucm2/conf.d/$codec"
done
(cd "$temp/root"; WORKDIR="$repo" bash "$repo/systems/chromebook_corsola/postinstall.sh")
for tool in install-to-emmc magneton-doctor; do
  [[ $(stat -c %a "$temp/root/usr/local/lib/magneton-imagebuilder/tools/$tool.sh") == 755 ]]
done
"$temp/root/usr/local/bin/magneton-install" --help >"$temp/help"
"$temp/root/usr/local/bin/magneton-doctor" --help >"$temp/doctor-help"
grep -q 'IHAVEABACKUP' "$repo/tools/install-to-emmc.sh" || grep -q 'IHAVEABACKUP' "$repo/scripts/chromebook-functions.sh"
. scripts/chromebook-functions.sh
printf 'IHAVEABACKUP\n' | ib_confirm_backup
for phrase in ihaveabackup 'IHAVEABACKUP ' 'ERASE /dev/mmcblk0' ''; do
  if printf '%s\n' "$phrase" | ib_confirm_backup; then echo 'Incorrect confirmation accepted' >&2; exit 1; fi
done
if printf 'IHAVEABACKUP\n' | bash tools/install-to-emmc.sh --install /dev/nonexistent; then exit 1; fi
modes=$(git -c safe.directory="$repo" ls-files -s 'tools/*.sh')
[[ -n "$modes" ]]
while read -r mode _ _ path; do
  [[ "$mode" == 100755 ]] || { echo "Command is not executable in Git: $path" >&2; exit 1; }
done <<<"$modes"
for codec in sof-mt8186_rt10 sof-mt8186_rt56; do
  [[ -d "$temp/root/usr/share/alsa/ucm2/$codec.off" ]]
  [[ ! -L "$temp/root/usr/share/alsa/ucm2/conf.d/$codec" ]]
done
mkdir "$temp/download"
printf 'corrupt archive\n' >"$temp/download/kernel-chromebook_corsola-aarch64.tar.gz"
if (export DOWNLOAD_DIR="$temp/download"; set -- chromebook_corsola aarch64 trixie; set -e; . systems/chromebook_corsola/get-files.sh) >"$temp/result" 2>&1; then
  echo 'Corrupt archive was accepted' >&2; exit 1
fi
grep -q FAILED "$temp/result"
[[ ! -e "$temp/download/boot-chromebook_corsola-aarch64.dd" ]]
if bash tools/install-to-emmc.sh --install /dev/nonexistent >"$temp/invalid-target" 2>&1; then
  echo 'Invalid install target accepted' >&2; exit 1
fi
if bash tools/install-to-emmc.sh --test-image "$temp/nonexistent.img" "$temp/root" >"$temp/invalid-test" 2>&1; then
  echo 'Unisolated installer test accepted' >&2; exit 1
fi
echo 'PASS: both audio codec defaults disabled; corrupt kernel rejected before extraction.'
