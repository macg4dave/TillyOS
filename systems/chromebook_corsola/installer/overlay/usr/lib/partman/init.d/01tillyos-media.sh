#!/bin/sh
# Fail closed before parted scans disks. Firmware substitutes the boot PARTUUID.
set -eu
# shellcheck source=systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/medium.sh
. /usr/lib/tillyos/medium.sh
udevadm settle
if ! medium=$(tillyos_medium); then
    # partman-base 237 aborts initialization on a failing init.d hook.
    logger -t tillyos 'Cannot uniquely identify installation medium; refusing partitioning.'
    exit 1
fi
# Diagnostic media: the log writer keeps writing its partition of this medium
# until the end of the installation. Leave that partition writable, and the
# whole-disk device too (a read-only disk makes every partition read-only);
# partman never sees this disk (31tillyos-media-hide.sh).
logpart=
if [ -f /run/tillyos-log.pid ] && [ -s /run/tillyos-log.part ]; then
    logpart=$(cat /run/tillyos-log.part)
    case "$logpart" in "${medium}"*) ;; *) logpart= ;; esac
fi
[ -n "$logpart" ] || blockdev --setro "$medium"
for part in /sys/class/block/"${medium##*/}"/*/partition; do
    [ -f "$part" ] || continue
    dev=/dev/$(basename "$(dirname "$part")")
    [ "$dev" != "$logpart" ] || continue
    blockdev --setro "$dev"
done
printf '%s\n' "$medium" >/run/tillyos-install-medium
if [ -n "$logpart" ]; then
    logger -t tillyos "Installation medium partitions protected read-only, except the log partition $logpart: $medium"
else
    [ "$(blockdev --getro "$medium")" = 1 ]
    logger -t tillyos "Installation medium protected read-only: $medium"
fi
