#!/bin/sh
# Debian runs this after debootstrap and before installing the target kernel.
set -eu
mkdir -p /target/etc/modprobe.d
cp /etc/modprobe.d/magneton-audio-disabled.conf /target/etc/modprobe.d/
# Keep the standard Debian firmware package and its update lifecycle.
apt-install firmware-mediatek
