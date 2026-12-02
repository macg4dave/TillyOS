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
# Diagnostic media: let the log writer make its last copy and unmount first.
if [ -f /run/tillyos-log.pid ]; then
    # The writer may already have exited; that is not an error.
    kill -TERM "$(cat /run/tillyos-log.pid)" 2>/dev/null || true
    waited=0
    while [ -f /run/tillyos-log.pid ] && [ "$waited" -lt 20 ]; do
        sleep 1
        waited=$((waited + 1))
    done
fi
blockdev --setro "$medium"
for part in /sys/class/block/"${medium##*/}"/*/partition; do
    [ -f "$part" ] || continue
    blockdev --setro "/dev/$(basename "$(dirname "$part")")"
done
[ "$(blockdev --getro "$medium")" = 1 ]
printf '%s\n' "$medium" >/run/tillyos-install-medium
logger -t tillyos "Installation medium protected read-only: $medium"
