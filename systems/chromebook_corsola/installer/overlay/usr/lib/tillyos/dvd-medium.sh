#!/bin/sh
# preseed/early_command: mount the package partition (ISO 9660) of the medium
# that booted at /cdrom and record it the way Debian's cdrom-detect records a
# USB disk ("hybrid"), so cdrom-detect, apt-setup and anna use it. Without
# this, cdrom-detect only scans USB partitions and whole disks, which misses
# SD cards and other disks. Never fails: cdrom-detect still searches itself.
set -u
# shellcheck source=systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/medium.sh
. /usr/lib/tillyos/medium.sh
log() { logger -t tillyos "$*"; }

# The medium appears once its storage driver has loaded.
found=
waited=0
while [ -z "$found" ]; do
    if medium=$(tillyos_medium); then
        for part in $(blkid -t TYPE=iso9660 -o device); do
            parent=$(basename "$(dirname "$(readlink -f "/sys/class/block/${part##*/}")")")
            [ "/dev/$parent" = "$medium" ] && found=$part
        done
    fi
    [ -n "$found" ] && break
    if [ "$waited" -ge 30 ]; then
        log 'DVD package partition not found; cdrom-detect will search for it.'
        exit 0
    fi
    sleep 1
    waited=$((waited + 1))
done

modprobe isofs 2>/dev/null || true
mkdir -p /cdrom
if ! mount -t iso9660 -o ro,exec "$found" /cdrom; then
    log "Cannot mount the DVD package partition $found."
    exit 0
fi
if [ ! -e /cdrom/.disk/info ]; then
    umount /cdrom
    log "$found is not a TillyOS package partition."
    exit 0
fi
debconf-set cdrom-detect/cdrom_device "$found"
debconf-set cdrom-detect/cdrom_fs iso9660
debconf-set cdrom-detect/hybrid true
# cdrom-detect finds /cdrom already mounted and exits before its last step,
# which queues these optional udebs for anna. Without apt-cdrom-setup (its
# 40cdrom generator adds the medium), "Configure the package manager" writes
# no source and fails, so the Software selection cannot run either.
codename=$(sed -n 's/^Codename: *//p' /cdrom/dists/*/Release 2>/dev/null | head -n1)
for udeb in apt-mirror-setup apt-cdrom-setup eject-udeb ${codename:+"$codename-support"}; do
    anna-install "$udeb" || log "Cannot queue $udeb for anna."
done
log "DVD packages: $found mounted at /cdrom ($(cat /cdrom/.disk/info))."
exit 0
