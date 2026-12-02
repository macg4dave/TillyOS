#!/bin/sh
# Diagnostic media only (kernel parameter tillyos.log). Every few seconds copy
# installer and kernel state to the TILLYOSLOG FAT partition of the medium that
# was booted, so a stall can be read later on Windows. 01tillyos-media.sh stops
# this writer (final copy, unmount) before it makes the medium read-only.
set -u
# shellcheck source=systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/medium.sh
. /usr/lib/tillyos/medium.sh
mnt=/run/tillyos-log
pidfile=/run/tillyos-log.pid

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
printf '%s\r\n' 'TillyOS diagnostic installer logs. Each boot-N folder is one boot.' \
    'Updated every 3 seconds: syslog.txt (installer and kernel), dmesg.txt,' \
    'modules.txt, ps.txt, blocked.txt (stacks of processes stuck in D state).' \
    'Writing stops when partitioning starts; d-i keeps later logs itself.' >"$mnt/README.TXT"
echo $$ >"$pidfile"
logger -t tillyos-log "Writing diagnostics to $part ($dir)"

snapshot() {
    # Cheapest first, so a later step that blocks still leaves a heartbeat.
    # /sys/module instead of /proc/modules, which needs the module mutex.
    cat /proc/uptime >"$dir/uptime.txt" 2>&1
    ls /sys/module >"$dir/modules.txt" 2>&1
    cp /var/log/syslog "$dir/syslog.txt" 2>/dev/null
    dmesg >"$dir/dmesg.txt" 2>&1
    ps >"$dir/ps.txt" 2>&1
    : >"$dir/blocked.txt"
    for status in /proc/[0-9]*/status; do
        grep -q '^State:[[:space:]]*D' "$status" 2>/dev/null || continue
        proc=${status%/status}
        { echo "== ${proc#/proc/} $(cat "$proc/comm" 2>/dev/null)"; cat "$proc/stack" 2>/dev/null; } \
            >>"$dir/blocked.txt"
    done
    sync
}
finish() {
    snapshot
    umount "$mnt"
    rm -f "$pidfile"
    exit 0
}
trap finish TERM
while :; do
    snapshot
    sleep 3
done
