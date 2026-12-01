#!/bin/sh
# After Debian's 30parted, discard its in-memory entry for the protected medium.
# libparted's read_only flag does not reflect BLKROSET on this installer kernel.
# Without exclusion, partman-cros changes its flags and later tries to commit it.
set -eu
# Supplied by Debian's partman-base udeb at runtime.
# shellcheck source=/dev/null
. /lib/partman/lib/base.sh
medium=$(cat /run/tillyos-install-medium)
case "$medium" in /dev/*) ;; *) exit 1 ;; esac
[ "$(blockdev --getro "$medium")" = 1 ]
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
