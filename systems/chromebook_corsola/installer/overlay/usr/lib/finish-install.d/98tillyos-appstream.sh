#!/bin/sh
# Restore normal APT index acquisition for the installed system.
rm -f /target/etc/apt/apt.conf.d/99tillyos-installer-no-appstream
