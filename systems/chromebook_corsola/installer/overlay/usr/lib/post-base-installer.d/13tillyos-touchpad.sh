#!/bin/sh
# Keep the graphical installer's libinput defaults in the installed system.
set -eu
config=/etc/X11/xorg.conf.d/90-tillyos-touchpad.conf
mkdir -p "/target${config%/*}"
cp "$config" "/target$config"
