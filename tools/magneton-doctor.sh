#!/usr/bin/env bash
# Passive baseline only. No package installation, root access, network or device writes.
set -euo pipefail
# shellcheck source=scripts/board-functions.sh
. "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/../scripts/board-functions.sh"
case "${1-}" in
    --help|-h) printf '%s\n' 'Usage: bash tools/magneton-doctor.sh' 'Read-only hardware summary. Review before sharing.'; exit 0 ;;
    '') ;;
    *) printf '%s\n' 'Unknown argument; use --help.' >&2; exit 2 ;;
esac
if (( $# > 0 )); then exit 2; fi
printf 'report_version=2\narchitecture=%s\nkernel=%s\n' "$(uname -m)" "$(uname -r)"
for spec in mesa:libgl1-mesa-dri mediatek_firmware:firmware-mediatek velvet_tools:velvet-tools alsa_ucm:alsa-ucm-conf; do
    name=${spec%%:*}
    package=${spec#*:}
    version=not-installed
    if command -v dpkg-query >/dev/null; then
        if installed=$(dpkg-query -W -f='${Version}' "$package" 2>/dev/null); then
            [[ "$installed" =~ ^[A-Za-z0-9.+:~_-]+$ ]] && version=$installed
        fi
    fi
    printf 'package_%s=%s\n' "$name" "$version"
done
session=${XDG_SESSION_TYPE:-unknown}
case "$session" in x11|wayland|tty) ;; *) session=unknown ;; esac
printf 'session_type=%s\n' "$session"
board=unknown
if [[ -r /proc/device-tree/compatible ]]; then
    if tr '\000' '\n' </proc/device-tree/compatible | ib_is_magneton_compatible; then
        board=magneton
    elif tr '\000' '\n' </proc/device-tree/compatible | grep -Fxq 'mediatek,mt8186'; then
        board=mt8186-unconfirmed
    fi
fi
printf 'board=%s\n' "$board"
awk '/^MemTotal:/ {print "memory_kib=" $2}' /proc/meminfo
for module in panfrost panthor mt7921e snd_sof; do
    state=not-observed
    if [[ -d /sys/module/$module ]]; then state=present; fi
    printf 'module_%s=%s\n' "$module" "$state"
done
shopt -s nullglob
nodes=(/dev/dri/renderD*)
printf 'drm_render_node_count=%s\n' "${#nodes[@]}"
for dev in /sys/block/mmcblk[0-9]*; do
    [[ -r "$dev/size" && -r "$dev/removable" ]] || continue
    name=${dev##*/}
    [[ "$name" =~ ^mmcblk[0-9]+$ ]] || continue
    printf 'storage_%s_sectors=%s\nstorage_%s_removable=%s\n' "$name" "$(cat "$dev/size")" "$name" "$(cat "$dev/removable")"
done
printf 'physical_graphics_test=not-run\n'
printf 'physical_boot_test=not-run\n'
