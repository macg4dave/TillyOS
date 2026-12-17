#!/bin/sh
# Complete the desktop first. Failed optional groups remain available in
# Software Centre after boot, even when the network drops during installation.
set -eu
rm -f /target/etc/apt/preferences.d/tillyos-installer-held-back.pref \
    /target/etc/apt/preferences.d/tillyos-installer-prefer-medium.pref
selection=/target/var/lib/tillyos-apps/selection
if ! apt-install tillyos-apps-common; then
    logger -t tillyos "Software Centre unavailable; install tillyos-apps-common later"
    exit 0
fi
[ -s "$selection" ] || exit 0
. /usr/share/debconf/confmodule
# Debconf reads replies on stdin. Keep the selection on a separate descriptor.
while IFS= read -r group <&7; do
    name=$(awk -F '\t' -v id="$group" '$1 == id { print $2; exit }' \
        /usr/share/tillyos/installer/apps.map) || name=
    if db_subst tillyos/progress/application APP "${name:-$group}"; then
        db_progress INFO tillyos/progress/application || true
    fi
    log-output -t tillyos in-target tillyos-software install "$group" ||
        logger -t tillyos "Optional group $group incomplete; retry in TillyOS Software Centre"
done 7<"$selection"
rm -f "$selection"
