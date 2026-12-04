#!/bin/sh
# Diagnostic media only (kernel parameter tillyos.log). Every few seconds copy
# installer and kernel state to the TILLYOSLOG FAT partition of the medium that
# was booted, so a failed installation can be read later on Windows. Writing
# continues to the end of the installation: 01tillyos-media.sh leaves this one
# partition writable while it runs, and finish-install's 99tillyos-log stops
# it (final copy, unmount) before the reboot.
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
printf '%s\r\n' 'TillyOS diagnostic installer logs. Each boot-N folder is one boot.' \
    'Updated every 3 seconds until the installer reboots: syslog.txt (installer' \
    'and kernel), dmesg.txt, modules.txt, input.txt, xorg.txt, ps.txt, blocked.txt (stacks of' \
    'processes stuck in D state), partman.txt, udebs.txt (installer components),' \
    'answers.txt (package source and software answers), and from the installed' \
    'system apt-term.txt, apt-history.txt and apt-sources.txt. syslog.0.txt is' \
    'the older part of the syslog if it was rotated.' >"$mnt/README.TXT"
echo $$ >"$pidfile"
printf '%s\n' "$part" >"$partfile"
logger -t tillyos-log "Writing diagnostics to $part ($dir)"

# Copy only when changed: the logs grow large during package installation.
# Copy beside the file and rename, so power lost mid-copy keeps the previous
# copy instead of an empty or partial file.
copy() {
    [ -f "$1" ] || return 0
    cmp -s "$1" "$2" 2>/dev/null && return 0
    cp "$1" "$2.new" 2>/dev/null && mv -f "$2.new" "$2" 2>/dev/null
}
# The answers that decide the package sources and Software selection. Only
# these namespaces: never passwords or the Wi-Fi passphrase.
answers() {
    awk '
        /^Name: / { keep = ($2 ~ /^(apt-setup|pkgsel|tasksel|cdrom|cdrom-detect|mirror|anna)\//) }
        /^$/ { if (keep) print ""; keep = 0; next }
        keep
    ' /var/lib/cdebconf/questions.dat >"$dir/answers.tmp" 2>/dev/null &&
        copy "$dir/answers.tmp" "$dir/answers.txt"
    rm -f "$dir/answers.tmp"
}
snapshot() {
    # Cheapest first, so a later step that blocks still leaves a heartbeat.
    # /sys/module instead of /proc/modules, which needs the module mutex.
    cat /proc/uptime >"$dir/uptime.txt" 2>&1
    ls /sys/module >"$dir/modules.txt" 2>&1
    copy /proc/bus/input/devices "$dir/input.txt"
    copy /var/log/Xorg.0.log "$dir/xorg.txt"
    copy /var/log/syslog "$dir/syslog.txt"
    # busybox syslogd may rotate a large log.
    copy /var/log/syslog.0 "$dir/syslog.0.txt"
    # The installer components anna loaded (apt-setup, pkgsel, ...).
    copy /var/lib/dpkg/status "$dir/udebs.txt"
    answers
    copy /var/log/partman "$dir/partman.txt"
    copy /target/var/log/apt/term.log "$dir/apt-term.txt"
    copy /target/var/log/apt/history.log "$dir/apt-history.txt"
    if [ -d /target/etc/apt ]; then
        for sources in /target/etc/apt/sources.list /target/etc/apt/sources.list.d/*; do
            [ -f "$sources" ] && { echo "== ${sources#/target}"; cat "$sources"; }
        done >"$dir/apt-sources.txt" 2>/dev/null
    fi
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
    rm -f "$pidfile" "$partfile"
    exit 0
}
trap finish TERM
while :; do
    snapshot
    sleep 3
done
