#!/bin/sh
# Before base-installer installs the target kernel: pin kernel packages to
# Debian trixie-backports (see the .pref file), so the installed kernel
# matches the installer's. The DVD medium carries only the backports kernel,
# so base-installer installs it from there. The finish-install hooks
# replace this bootstrap preference with the TillyOS upgrade policy and add
# the trixie-backports source for later updates.
set -eu
mkdir -p /target/etc/apt/preferences.d
cp /usr/share/tillyos/kernel-backports.pref /target/etc/apt/preferences.d/tillyos-kernel-backports
cp /usr/share/tillyos/mesa-backports.pref /target/etc/apt/preferences.d/tillyos-installer-mesa.pref
