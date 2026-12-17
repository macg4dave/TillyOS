#!/bin/sh
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
installer=systems/chromebook_corsola/installer
sh "$installer/build-panel.sh" "$tmp/arm64.so"
readelf -h "$tmp/arm64.so" | grep -q AArch64
flags="-Wno-deprecated-declarations -Wall -Wextra -Werror $(pkg-config --cflags gtk+-2.0)"
# shellcheck disable=SC2086
cc $flags -fPIC -shared -DINSTALLER_LOG='"syslog"' "$installer/progress-log.c" -o "$tmp/panel.so"
# shellcheck disable=SC2086,SC2046
cc $flags tests/installer-panel.c -o "$tmp/check" $(pkg-config --libs gtk+-2.0)
(cd "$tmp" && G_DEBUG=fatal-warnings GTK_MODULES="$tmp/panel.so" xvfb-run -a ./check)
