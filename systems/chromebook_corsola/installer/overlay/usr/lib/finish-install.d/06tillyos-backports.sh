#!/bin/sh
# The kernel came from the DVD medium. Add Debian trixie-backports, where its
# updates are published, on the mirror apt-setup configured (or Debian's
# default mirror if the installation had no network). Not refreshed here:
# the network may be absent; APT reads it at the first update.
set -eu
sources=/target/etc/apt/sources.list.d/tillyos-kernel-backports.sources
[ ! -e "$sources" ] || exit 0
mirror=$(awk '$1 == "deb" && $2 ~ /^https?:\/\// && $3 !~ /security/ { print $2; exit }' \
    /target/etc/apt/sources.list 2>/dev/null || true)
[ -n "$mirror" ] || mirror=https://deb.debian.org/debian/
mkdir -p /target/etc/apt/sources.list.d
printf '%s\n' 'Types: deb' "URIs: $mirror" 'Suites: trixie-backports' 'Components: main' \
    'Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg' >"$sources"
logger -t tillyos "Added trixie-backports on $mirror for kernel updates"
