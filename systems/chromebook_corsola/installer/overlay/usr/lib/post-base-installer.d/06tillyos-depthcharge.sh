#!/bin/sh
# Before depthcharge-tools-installer builds the first boot image: apply the
# upstream Steelix/Magneton dt-compatible fix through depthcharge-tools' own
# config.d, so the installer and later kernel updates find the Magneton DTBs.
set -eu
mkdir -p /target/etc/depthcharge-tools/config.d /target/etc/kernel
cp /usr/share/tillyos/depthcharge-tools-steelix.conf \
    /target/etc/depthcharge-tools/config.d/tillyos-steelix
# depthcharge-tools otherwise falls back to the live installer command line.
cp /usr/share/tillyos/target-kernel-cmdline /target/etc/kernel/cmdline
