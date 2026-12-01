#!/bin/bash
set -e -o pipefail
# Debian tools for developing on the target without privileged image construction.
apt-get -y install build-essential make shellcheck python3 python3-yaml v4l-utils vainfo iw
user=$(getent passwd 1000 | cut -d: -f1)
test -n "$user"
chage -d 0 "$user"
# Keep services from starting while assembling the image.
test -s /etc/modprobe.d/magneton-audio-disabled.conf
