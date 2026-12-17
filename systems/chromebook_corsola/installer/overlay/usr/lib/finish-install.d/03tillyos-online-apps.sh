#!/bin/sh
# Complete the desktop first. Failed optional groups remain available in
# Software Centre after boot, even when the network drops during installation.
set -eu
rm -f /target/etc/apt/preferences.d/tillyos-installer-held-back.pref
selection=/target/var/lib/tillyos-apps/selection
if ! apt-install tillyos-apps-common; then
    logger -t tillyos "Software Centre unavailable; install tillyos-apps-common later"
    exit 0
fi
[ -s "$selection" ] || exit 0
while IFS= read -r group; do
    log-output -t tillyos in-target /usr/lib/tillyos-apps/centre install "$group" ||
        logger -t tillyos "Optional group $group incomplete; retry in TillyOS Software Centre"
done <"$selection"
rm -f "$selection"
