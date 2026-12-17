#!/bin/sh
# cdebconf loads GTK 2 globally. The supported build hosts and target use
# little-endian LP64. Use native GTK headers but exclude x86 libc headers.
set -eu
flags=$(pkg-config --cflags gtk+-2.0)
flags=$(printf '%s\n' "$flags" | sed 's|-I/usr/include/x86_64-linux-gnu||g')
# shellcheck disable=SC2086
aarch64-linux-gnu-gcc -shared -fPIC -Os -s -Wall -Wextra -Werror \
    -Wno-deprecated-declarations $flags "$(dirname "$0")/progress-log.c" -o "$1"
