#!/bin/sh
set -eu

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
ec=$root/sys/devices/platform/soc/11010000.spi/spi_master/spi1/spi1.0
mkdir -p "$root/proc/device-tree" "$root/proc/bus/input" \
    "$root/sys/bus/spi/devices/spi0.0" "$root/bin" "$ec"
ln -s "$ec" "$root/sys/bus/spi/devices/spi1.0"
printf '#!/bin/sh\nexit 0\n' >"$root/bin/sleep"
chmod +x "$root/bin/sleep"
export PATH="$root/bin:$PATH"

# Run the installed service's pre-start command against a fake proc and sys.
helper=$(sed -n 's|^ExecStartPre=/bin/sh /usr/lib/tillyos/||p' kernel/20-tillyos-magneton-keyboard.conf)
sed -e "s|/proc/|$root/proc/|g" -e "s|/sys/|$root/sys/|g" "kernel/$helper" >"$root/check.sh"
compatible=$root/proc/device-tree/compatible
input=$root/proc/bus/input/devices
driver=$ec/driver

expect_unblessed() {
    if sh "$root/check.sh" 2>"$root/log"; then
        echo "allowed blessing without $1" >&2
        exit 1
    fi
    grep -Fq 'leaving the boot slot unblessed' "$root/log"
}

printf 'linux,dummy-virt\000' >"$compatible"
sh "$root/check.sh"
printf 'mediatek,mt8186\000google,steelix\000' >"$compatible"
printf 'N: Name="cros_ec"\n' >"$input"
expect_unblessed 'a bound EC driver'

mkdir "$root/sys/cros-ec-spi"
ln -s "$root/sys/cros-ec-spi" "$root/sys/bus/spi/devices/spi0.0/driver"
expect_unblessed 'a bound driver on the EC controller'
ln -s "$root/sys/cros-ec-spi" "$driver"
printf 'N: Name="USB Keyboard"\n' >"$input"
expect_unblessed 'the built-in keyboard'

printf 'N: Name="cros_ec"\n' >>"$input"
sh "$root/check.sh"
