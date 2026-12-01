#!/bin/sh
# Fail closed before parted scans disks. Firmware substitutes the boot PARTUUID.
set -eu
guid=$(tr ' ' '\n' </proc/cmdline | sed -n 's/^kern_guid=//p' | tr A-F a-f)
udevadm settle
medium=
if [ -n "$guid" ]; then
    if matches=$(blkid -t "PARTUUID=$guid" -o device); then
        # Ambiguous UUIDs (e.g. two copies of the installer) are unsafe.
        if [ "$(printf '%s\n' "$matches" | wc -l)" -eq 1 ] && [ -b "$matches" ]; then
            part=$(readlink -f "/sys/class/block/${matches##*/}")
            if [ -f "$part/partition" ]; then
                medium=/dev/$(basename "$(dirname "$part")")
            fi
        fi
    fi
fi
if [ -z "$medium" ]; then
    # partman-base 237 aborts initialization on a failing init.d hook.
    logger -t tillyos 'Cannot uniquely identify installation medium; refusing partitioning.'
    exit 1
fi
blockdev --setro "$medium"
for part in /sys/class/block/"${medium##*/}"/*/partition; do
    [ -f "$part" ] || continue
    blockdev --setro "/dev/$(basename "$(dirname "$part")")"
done
[ "$(blockdev --getro "$medium")" = 1 ]
printf '%s\n' "$medium" >/run/tillyos-install-medium
logger -t tillyos "Installation medium protected read-only: $medium"
