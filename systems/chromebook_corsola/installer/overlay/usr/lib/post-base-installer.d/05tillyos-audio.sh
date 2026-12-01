#!/bin/sh
# Debian runs this after debootstrap and before installing the target kernel.
set -eu
mkdir -p /target/etc/modprobe.d
cp /etc/modprobe.d/magneton-audio-disabled.conf /target/etc/modprobe.d/
# base-installer's temporary APT source has only main. Use the already verified
# Debian package via apt-install's standard local-package support, before the
# first target initramfs is generated. apt-setup enables updates afterwards.
set -- /firmware/firmware-mediatek_*_all.deb
[ "$#" -eq 1 ] && [ -f "$1" ]
target_tmp=$(mktemp -d /target/tmp/tillyos-firmware.XXXXXX)
trap 'rm -r -- "$target_tmp"' EXIT
chmod 755 "$target_tmp"
cp "$1" "$target_tmp/firmware-mediatek.deb"
apt-install "${target_tmp#/target}/firmware-mediatek.deb"
