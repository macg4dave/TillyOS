#!/bin/sh
# Before depthcharge-tools-installer builds the first boot image: apply the
# upstream Steelix/Magneton dt-compatible fix through depthcharge-tools' own
# config.d, so the installer and later kernel updates find the Magneton DTBs.
set -eu
mkdir -p /target/etc/depthcharge-tools/config.d
cp /usr/share/tillyos/depthcharge-tools-steelix.conf \
    /target/etc/depthcharge-tools/config.d/tillyos-steelix
