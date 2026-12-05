#!/bin/sh
# Install the TillyOS base system and the other TillyOS packages into the
# target without prompting. finish-install runs after tasksel, so the
# desktop is already there; apt-install takes the packages' Debian
# dependencies from the DVD medium. There is no question: TillyOS
# always ships its branding and apps. The installer build stages the
# packages and the validator checks they are all present.
set -eu
set -- /tillyos-packages/*.deb
[ -f "$1" ]
target_tmp=$(mktemp -d /target/tmp/tillyos-packages.XXXXXX)
trap 'rm -r -- "$target_tmp"' EXIT
chmod 755 "$target_tmp"
cp "$@" "$target_tmp/"
set --
for deb in "$target_tmp"/*.deb; do
    set -- "$@" "${deb#/target}"
done
apt-install "$@"
# tillyos-basesystem now owns the persistent Mesa preference.
rm -f /target/etc/apt/preferences.d/tillyos-installer-mesa.pref
