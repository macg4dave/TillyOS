#!/bin/sh
# Install every TillyOS package (branding, wallpapers, boot splash, Settings
# and tools) into the target. finish-install runs after tasksel, so the
# desktop is already there; apt-install fetches the packages' Debian
# dependencies from the configured mirror. There is no question: TillyOS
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
