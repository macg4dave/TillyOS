#!/bin/sh
# Remove what only the installation needed from the installed system. This
# runs after Debian's 10apt-cdrom-setup, whose APT refresh still skips
# translations and AppStream, and before 94save-logs and 95umount: after
# 95umount, /target is no longer the installed system.
set -u
# Normal APT index acquisition (lib/tillyos/debian-sources.sh deferred it).
rm -f /target/etc/apt/apt.conf.d/99tillyos-installer-no-appstream
# Debian's task list, which pre-pkgsel.d/10tillyos-apps.sh filtered for the
# Software selection screen.
tasks=/target/usr/share/tasksel/descs/debian-tasks.desc
if [ -f "$tasks.tillyos-original" ]; then
    mv -f "$tasks.tillyos-original" "$tasks" ||
        logger -t tillyos "Could not restore Debian's task list"
fi
rm -f "$tasks.tillyos"
# 03tillyos-online-apps.sh removes the selection after using it, but not
# when Software Centre could not be installed.
rm -f /target/var/lib/tillyos-apps/selection
rmdir /target/var/lib/tillyos-apps 2>/dev/null || :
exit 0
