#!/bin/sh
# Generic ARM64 targets in installer tests have no Magneton embedded controller.
set -eu
if ! grep -zFxq google,steelix /proc/device-tree/compatible 2>/dev/null; then
    exit 0
fi

for _ in 1 2 3 4 5 6 7 8 9 10; do
    for ec in /sys/bus/spi/devices/spi*.0; do
        case "$(readlink -f "$ec")" in
            */11010000.spi/*)
                driver=$(readlink "$ec/driver") || continue
                if [ "${driver##*/}" = cros-ec-spi ] &&
                    grep -Fxq 'N: Name="cros_ec"' /proc/bus/input/devices; then
                    exit 0
                fi
                ;;
        esac
    done
    sleep 2
done
echo 'Magneton built-in keyboard did not register; leaving the boot slot unblessed.' >&2
exit 1
