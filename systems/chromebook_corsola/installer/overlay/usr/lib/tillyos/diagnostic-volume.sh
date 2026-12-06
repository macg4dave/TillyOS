#!/bin/sh
# Run the Rust snapshot writer on the boot medium's diagnostic volume.
set -u
# shellcheck source=systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/medium.sh
. /usr/lib/tillyos/medium.sh
mnt=/run/tillyos-log
pidfile=/run/tillyos-log.pid
partfile=/run/tillyos-log.part

# The medium appears whenever its storage driver is loaded (at boot or during
# d-i hardware detection), so poll until then. Once partitioning has protected
# the medium (01tillyos-media.sh), it must not be written: stop waiting.
logger -t tillyos-log 'Waiting for the TILLYOSLOG partition on the installation medium.'
part=
while [ -z "$part" ]; do
    if [ -e /run/tillyos-install-medium ]; then
        logger -t tillyos-log 'Medium already protected; not logging.'
        exit 0
    fi
    if medium=$(tillyos_medium); then
        for candidate in $(blkid -t LABEL=TILLYOSLOG -o device); do
            parent=$(basename "$(dirname "$(readlink -f "/sys/class/block/${candidate##*/}")")")
            [ "/dev/$parent" = "$medium" ] && part=$candidate
        done
    fi
    [ -n "$part" ] || sleep 2
done
mkdir -p "$mnt"
mount -t vfat -o flush "$part" "$mnt" || { logger -t tillyos-log "Cannot mount $part"; exit 1; }
n=1
while [ -e "$mnt/boot-$n" ]; do n=$((n + 1)); done
dir=$mnt/boot-$n
mkdir "$dir"
echo $$ >"$pidfile"
printf '%s\n' "$part" >"$partfile"
logger -t tillyos-log "Writing diagnostics to $part ($dir)"

finish() {
    /usr/lib/tillyos/tillyos-diagnostic-log "$dir"
    umount "$mnt"
    rm -f "$pidfile" "$partfile"
    exit 0
}
trap finish TERM
while :; do
    /usr/lib/tillyos/tillyos-diagnostic-log "$dir"
    sleep 3
done
