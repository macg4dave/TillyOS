#!/bin/sh
# 09tillyos-debian-sources.sh kept AppStream data and icons out of the
# installer's APT update; the installed system fetches them at its first one.
set -eu
rm -f /target/etc/apt/apt.conf.d/99tillyos-installer-no-appstream
