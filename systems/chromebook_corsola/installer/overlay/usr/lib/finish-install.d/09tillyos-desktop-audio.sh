#!/bin/sh
set -eu

# The custom Magneton profile includes shared UCM files from this package.
apt-install alsa-ucm-conf

# PulseAudio startup can produce a loud tone on Magneton. Switch desktop
# installs to PipeWire before first boot, including tasks that install PulseAudio.
for session in /target/usr/share/xsessions/*.desktop /target/usr/share/wayland-sessions/*.desktop; do
    [ -f "$session" ] || continue
    apt-install --allow-remove pipewire-audio
    exit 0
done
