#!/bin/sh
# Remove what only the installation needed from the installed system. This
# runs before 94save-logs and 95umount: after 95umount, /target is no longer
# the installed system.
set -u
# Debian's task list, which pre-pkgsel.d/10tillyos-apps.sh filtered so that
# tasksel installs the TillyOS desktop without asking.
tasks=/target/usr/share/tasksel/descs/debian-tasks.desc
if [ -f "$tasks.tillyos-original" ]; then
    mv -f "$tasks.tillyos-original" "$tasks" ||
        logger -t tillyos "Could not restore Debian's task list"
fi
rm -f "$tasks.tillyos"
exit 0
