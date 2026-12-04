#!/bin/sh
# Generic ARM64 targets in installer tests have no Magneton embedded controller.
set -eu
if ! grep -zFxq google,steelix /proc/device-tree/compatible 2>/dev/null; then
    exit 0
fi

for _ in 1 2 3 4 5 6 7 8 9 10; do
    if [ -L /sys/bus/spi/devices/spi0.0/driver ] &&
        grep -Fxq 'N: Name="cros_ec"' /proc/bus/input/devices; then
        exit 0
    fi
    sleep 2
done
echo 'Magneton built-in keyboard did not register; leaving the boot slot unblessed.' >&2
exit 1
