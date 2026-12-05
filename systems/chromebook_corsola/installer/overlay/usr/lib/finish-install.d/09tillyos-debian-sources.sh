#!/bin/sh
# The installation takes every package from the DVD medium: preseed.cfg turns
# off apt-setup's network mirror and update services. Give the installed system
# Debian's archive, updates and security updates for later. Not refreshed
# here: the network may be absent; APT reads them at the first update.
# Runs before Debian's 10apt-cdrom-setup disables the medium's entry.
set -eu
sources=/target/etc/apt/sources.list.d/debian.sources
[ ! -e "$sources" ] || exit 0
# A preseeded network mirror already provides these.
if grep -Eq '^deb https?://' /target/etc/apt/sources.list 2>/dev/null; then
    exit 0
fi
# HTTPS needs the CA bundle; it comes from the medium.
apt-install ca-certificates || logger -t tillyos "ca-certificates not installed"
mkdir -p /target/etc/apt/sources.list.d
keyring=/usr/share/keyrings/debian-archive-keyring.gpg
printf '%s\n' \
    'Types: deb' 'URIs: https://deb.debian.org/debian/' 'Suites: trixie trixie-updates' \
    'Components: main non-free-firmware' "Signed-By: $keyring" '' \
    'Types: deb' 'URIs: https://security.debian.org/debian-security/' 'Suites: trixie-security' \
    'Components: main non-free-firmware' "Signed-By: $keyring" >"$sources"
logger -t tillyos "Added Debian trixie, updates and security sources for the installed system"
# Debian's 10apt-cdrom-setup then refreshes these sources. Leave the software
# centres' AppStream data and icons (over 30 MB with every desktop) to the
# installed system's first update: on Magneton's Wi-Fi they took most of the
# ten minutes finish-install spent. 98tillyos-appstream.sh removes this.
mkdir -p /target/etc/apt/apt.conf.d
for target in DEP-11 DEP-11-icons-small DEP-11-icons DEP-11-icons-large \
    DEP-11-icons-hidpi DEP-11-icons-large-hidpi; do
    printf 'Acquire::IndexTargets::deb::%s::DefaultEnabled "false";\n' "$target"
done >/target/etc/apt/apt.conf.d/99tillyos-installer-no-appstream
