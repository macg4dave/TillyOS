#!/bin/sh
# After Debian's 30parted, discard its in-memory entry for the protected medium.
# libparted's read_only flag does not reflect BLKROSET on this installer kernel.
# Without exclusion, partman-cros changes its flags and later tries to commit it.
# Debian's library uses optional unset variables; its callers use errexit only.
set -e
# Supplied by Debian's partman-base udeb at runtime.
# shellcheck source=/dev/null
. /lib/partman/lib/base.sh
# shellcheck source=systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/medium.sh
. /usr/lib/tillyos/medium.sh
: "${DEVICES:?partman device-state directory is required}"
medium=$(cat /run/tillyos-install-medium)
case "$medium" in /dev/*) ;; *) exit 1 ;; esac
# Read-only, or a diagnostic medium whose log partition stays writable.
if [ "$(blockdev --getro "$medium")" != 1 ]; then
    [ -s /run/tillyos-log.pid ] && [ -s /run/tillyos-log.part ] || exit 1
    tillyos_partition "$medium" "$(cat /run/tillyos-log.part)" 3 || exit 1
fi
name=$(printf '%s' "$medium" | sed 's:/:=:g')
dev=$DEVICES/$name
if [ -d "$dev" ]; then
    [ "$(cat "$dev/device")" = "$medium" ]
    cd "$dev"
    # partman-base's CLOSE discards the object without committing its changes.
    open_dialog CLOSE
    close_dialog
    cd /
    rm -r -- "$dev"
fi
