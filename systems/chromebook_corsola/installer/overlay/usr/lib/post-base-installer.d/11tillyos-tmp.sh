#!/bin/sh
# Keep /tmp on the root filesystem. Debian 13 mounts a tmpfs there, which on
# Magneton's 8 GB of RAM competes with applications. Masking tmp.mount is the
# method in Debian's trixie release notes; this is the link `systemctl mask`
# creates.
set -eu
mkdir -p /target/etc/systemd/system
ln -sfn /dev/null /target/etc/systemd/system/tmp.mount
