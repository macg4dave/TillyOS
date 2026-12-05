#!/bin/sh
# Install the reviewed MT8186 SOF UCM profile (see
# /usr/share/tillyos/ucm2/PROVENANCE) until Debian's alsa-ucm-conf ships it.
# Without it the AFE routes stay off and sound servers probe raw PCMs.
set -eu
profile=MediaTek/mt8186-sof/mt6366-rt1019-rt5682s
ucm=/target/usr/share/alsa/ucm2
mkdir -p "$ucm/$profile" "$ucm/conf.d/sof-mt8186_rt10"
cp /usr/share/tillyos/ucm2/$profile/*.conf "$ucm/$profile/"
ln -sfn "../../$profile/sof-mt8186-mt6366-rt1019-rt5682s.conf" \
    "$ucm/conf.d/sof-mt8186_rt10/sof-mt8186_rt1019_rt5682s.conf"

# Install desktop defaults for Xfce and the optional GNOME Camera (tillyos-basesystem
# ships the Xorg display and WirePlumber microphone policy).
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
