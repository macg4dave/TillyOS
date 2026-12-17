#!/bin/sh
# Before base-installer installs the kernel: the audio and CPU kernel fixes
# and the desktop defaults. tillyos-basesystem, installed by
# finish-install.d/07tillyos-packages.sh before the first boot, ships the
# reviewed MT8186 SOF UCM profile, the Xorg display and the WirePlumber
# microphone policy.
set -eu

# Desktop defaults for Xfce and the optional GNOME Camera.
cp -R /usr/share/tillyos/desktop/. /target/

# The sound card and CPU SVS also need kernel fixes Debian's kernel lacks
# (each tree's PROVENANCE). Register every tree with Debian's DKMS before
# base-installer installs the kernel (after 07tillyos-kernel pins headers to
# backports): DKMS's kernel postinst hook then builds them before the
# initramfs and boot image are made.
# Each tree is named <PACKAGE_NAME>-<PACKAGE_VERSION>, as DKMS places it.
apt-install dkms linux-headers-arm64
target_tmp=$(mktemp -d /target/tmp/tillyos-dkms.XXXXXX)
trap 'rm -r -- "$target_tmp"' EXIT
for tree in /usr/share/tillyos/dkms/*/; do
    tree=${tree%/}
    name=${tree##*/}
    # A repeated hook run keeps the trees DKMS already registered.
    [ ! -e "/target/usr/src/$name" ] || continue
    cp -R "$tree" "$target_tmp/$name"
    log-output -t tillyos in-target dkms add "${target_tmp#/target}/$name"
done
