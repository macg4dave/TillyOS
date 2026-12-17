#!/bin/sh
# preseed.cfg turns off apt-setup's network mirror and update services, and
# the installation uses only the medium. Give the installed system Debian's
# archive, updates and security updates for after installation, unless a
# preseeded network mirror already provides them. Not refreshed here: APT
# reads them once the installed system is online.
# Runs before Debian's 10apt-cdrom-setup disables the medium's entry.
set -eu
sources=/target/etc/apt/sources.list.d/debian.sources
[ ! -e "$sources" ] || exit 0
if grep -Eq '^[[:space:]]*deb[[:space:]]+(\[[^]]*\][[:space:]]+)?https?://' \
    /target/etc/apt/sources.list 2>/dev/null; then
    exit 0
fi
# HTTPS needs the CA bundle; it comes from the medium.
apt-install ca-certificates || logger -t tillyos "ca-certificates not installed"
mkdir -p "${sources%/*}"
keyring=/usr/share/keyrings/debian-archive-keyring.gpg
printf '%s\n' \
    'Types: deb' 'URIs: https://deb.debian.org/debian/' 'Suites: trixie trixie-updates' \
    'Components: main non-free-firmware' "Signed-By: $keyring" '' \
    'Types: deb' 'URIs: https://security.debian.org/debian-security/' 'Suites: trixie-security' \
    'Components: main non-free-firmware' "Signed-By: $keyring" >"$sources"
logger -t tillyos "Added Debian trixie, updates and security sources"
