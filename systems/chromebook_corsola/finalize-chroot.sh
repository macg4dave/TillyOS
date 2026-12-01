#!/bin/bash
set -e -o pipefail
# Debian tools for developing on the target without privileged image construction.
xargs apt-get -y install </usr/local/share/magneton-imagebuilder/device-packages.txt
user=$(getent passwd 1000 | cut -d: -f1)
test -n "$user"
chage -d 0 "$user"
# Keep services from starting while assembling the image.
test -s /etc/modprobe.d/magneton-audio-disabled.conf
