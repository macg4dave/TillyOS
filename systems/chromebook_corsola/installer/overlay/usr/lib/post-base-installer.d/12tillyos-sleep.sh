#!/bin/sh
# Suspend to idle on the installed system, with the EC sleep-hang timer
# disabled for each suspend (see the two policy files for the reasons).
set -eu
src=/usr/share/tillyos/sleep
unit=tillyos-cros-ec-sleep-timeout.service
mkdir -p /target/etc/systemd/sleep.conf.d \
	/target/etc/systemd/system/systemd-suspend.service.requires
cp "$src/magneton-sleep.conf" /target/etc/systemd/sleep.conf.d/tillyos-magneton.conf
cp "$src/$unit" "/target/etc/systemd/system/$unit"
ln -sfn "/etc/systemd/system/$unit" \
	"/target/etc/systemd/system/systemd-suspend.service.requires/$unit"
