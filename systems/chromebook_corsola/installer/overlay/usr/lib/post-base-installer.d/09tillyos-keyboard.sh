#!/bin/sh
# Keep the installer's built-in keyboard mapping on the installed system.
set -eu
rule=/etc/udev/rules.d/99-magneton-function-keys.rules
mkdir -p /target/etc/udev/rules.d
cp "$rule" "/target$rule"
