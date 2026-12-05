#!/bin/sh
# The installed TillyOS metapackage now owns the exact kernel dependencies.
set -eu
status=$(in-target --pass-stdout dpkg-query -W -f="\${Status}" tillyos-kernel-magneton)
[ "$status" = 'install ok installed' ]
log-output -t tillyos in-target apt-get -y remove \
    linux-base-arm64 linux-image-arm64 linux-modules-arm64 linux-headers-arm64
rm -f /target/etc/apt/preferences.d/tillyos-kernel-backports
