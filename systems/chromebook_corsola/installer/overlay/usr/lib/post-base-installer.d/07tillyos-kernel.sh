#!/bin/sh
# Before base-installer installs the target kernel: pin kernel packages to
# Debian trixie-backports (see the .pref file), so the installed kernel
# matches the installer's. The DVD medium carries only the backports kernel,
# so base-installer installs it from there. The finish-install hooks
# replace this bootstrap preference with the TillyOS upgrade policy. If the
# base system came from a network mirror instead, add backports on it now.
set -eu
mkdir -p /target/etc/apt/sources.list.d /target/etc/apt/preferences.d
cp /usr/share/tillyos/kernel-backports.pref /target/etc/apt/preferences.d/tillyos-kernel-backports
cp /usr/share/tillyos/mesa-backports.pref /target/etc/apt/preferences.d/tillyos-installer-mesa.pref
# The first "deb" line's URI, after any [options]. No list: the medium.
mirror=$(awk '$1 == "deb" {
        i = 2
        if ($i ~ /^\[/) { while (i < NF && $i !~ /\]$/) i++; i++ }
        print $i; exit
    }' /target/etc/apt/sources.list 2>/dev/null || :)
case "$mirror" in
    http://*|https://*) ;;
    *) logger -t tillyos "Base system from $mirror; kernel from the medium"; exit 0 ;;
esac
printf '%s\n' 'Types: deb' "URIs: $mirror" 'Suites: trixie-backports' 'Components: main' \
    'Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg' \
    >/target/etc/apt/sources.list.d/tillyos-kernel-backports.sources
log-output -t tillyos in-target apt-get update
