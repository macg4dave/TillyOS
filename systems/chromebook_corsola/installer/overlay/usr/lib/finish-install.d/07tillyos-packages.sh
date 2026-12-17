#!/bin/sh
# Install the TillyOS base system and the other TillyOS packages into the
# target without prompting. finish-install runs after tasksel, so the
# desktop is already there. The DVD medium carries the packages and their
# Debian dependencies; the installer build lists them in
# /usr/share/tillyos/installer/packages and the validator checks that the
# medium offers each at that version. There is no question: TillyOS always
# ships its branding and apps.
set -eu
set --
while IFS= read -r package || [ -n "$package" ]; do
    [ -z "$package" ] || set -- "$@" "$package"
done </usr/share/tillyos/installer/packages
[ "$#" -gt 0 ]
apt-install "$@"
# tillyos-basesystem now owns the persistent Mesa preference.
rm -f /target/etc/apt/preferences.d/tillyos-installer-mesa.pref
