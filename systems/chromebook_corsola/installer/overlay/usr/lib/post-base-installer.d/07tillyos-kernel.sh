#!/bin/sh
# Before base-installer installs the target kernel: enable Debian
# trixie-backports on the mirror debootstrap used and pin kernel packages to
# it, so the installed kernel matches the installer's (see the .pref file).
set -eu
mirror=$(awk '$1 == "deb" { print $2; exit }' /target/etc/apt/sources.list)
case "$mirror" in http://*|https://*) ;; *) logger -t tillyos "No target mirror found"; exit 1 ;; esac
mkdir -p /target/etc/apt/sources.list.d /target/etc/apt/preferences.d
printf '%s\n' 'Types: deb' "URIs: $mirror" 'Suites: trixie-backports' 'Components: main' \
    'Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg' \
    >/target/etc/apt/sources.list.d/tillyos-kernel-backports.sources
cp /usr/share/tillyos/kernel-backports.pref /target/etc/apt/preferences.d/tillyos-kernel-backports
log-output -t tillyos in-target apt-get update
