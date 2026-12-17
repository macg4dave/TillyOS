#!/bin/sh
# tasksel has installed the desktop. Lift the hold on the recommendations the
# desktops do without (pre-pkgsel.d/10tillyos-apps.sh) and install TillyOS
# Software Centre from the medium. It offers all optional software, including
# KDE Plasma, after installation.
set -eu
rm -f /target/etc/apt/preferences.d/tillyos-installer-held-back.pref
apt-install tillyos-apps-common
