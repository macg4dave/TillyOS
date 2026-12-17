#!/bin/sh
# The kernel came from the DVD medium. Keep the Debian trixie-backports suite
# available for kernel updates, on a preseeded network mirror if there is one
# and otherwise on Debian's default mirror. Not refreshed here: APT reads it
# once the installed system is online.
set -eu
sources=/target/etc/apt/sources.list.d/tillyos-kernel-backports.sources
[ ! -e "$sources" ] || exit 0
# The first network "deb" line that is not security's, after any [options].
mirror=$(awk '$1 == "deb" {
        i = 2
        if ($i ~ /^\[/) { while (i < NF && $i !~ /\]$/) i++; i++ }
        if ($i ~ /^https?:\/\// && $(i + 1) !~ /security/) { print $i; exit }
    }' /target/etc/apt/sources.list 2>/dev/null || true)
[ -n "$mirror" ] || mirror=https://deb.debian.org/debian/
mkdir -p /target/etc/apt/sources.list.d
printf '%s\n' 'Types: deb' "URIs: $mirror" 'Suites: trixie-backports' 'Components: main' \
    'Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg' >"$sources"
logger -t tillyos "Added trixie-backports on $mirror for kernel updates"
