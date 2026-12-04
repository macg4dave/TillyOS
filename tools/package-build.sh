#!/bin/sh
# Build the TillyOS .deb files (make packages) from a copy of the checkout
# whose file modes come from Git rather than from the mount. Docker Desktop
# shows every file of a Windows checkout as executable, and debhelper runs an
# executable config file such as debian/tillyos-archive.install as a script.
#
# The copy holds the checkout's tracked and untracked, non-ignored files.
# Executable bits come from Git's index: stage a new script with
# `git add --chmod=+x` (or plain `git add` on Linux). build/ is linked, not
# copied, so the Cargo cache, the package target directory and
# build/packages stay in the checkout. dpkg-buildpackage writes into the
# copy's parent, never the checkout's.
#
# Usage, from the checkout root: sh tools/package-build.sh [core]
set -eu
scope=${1:-all}

source_dir=$(pwd)
work="${TMPDIR:-/tmp}/tillyos-package-build-$(id -u)"
copy="$work/source"

in_git() { git -c safe.directory='*' -C "$source_dir" "$@"; }

# Keep this path fixed: dpkg's CFLAGS carry -ffile-prefix-map=<source>=.,
# and crates with C build scripts rebuild (with all their dependents)
# whenever CFLAGS change. The copy itself is remade on every run.
rm -rf "$work"
mkdir -p "$copy" "$source_dir/build"

# Deleted but still tracked files are skipped by --ignore-failed-read.
in_git ls-files -z --cached --others --exclude-standard --deduplicate |
    tar --create --file=- --null --no-recursion --ignore-failed-read \
        --warning=no-failed-read --directory="$source_dir" --files-from=- |
    tar -C "$copy" -xf -

find "$copy" -type d -exec chmod 0755 {} +
find "$copy" -type f -exec chmod 0644 {} +
# shellcheck disable=SC2016 # the inner sh expands $file
in_git ls-files -z --stage |
    sed -z -n 's/^100755 [0-9a-f]* [0-3]\t//p' |
    (cd "$copy" && xargs -0 -r sh -c \
        'for file; do if [ -f "$file" ]; then chmod 0755 "$file"; fi; done' sh)

rm -rf "$copy/build"
ln -s "$source_dir/build" "$copy/build"

cd "$copy"
# The package build runs offline; fetch for the build machine and, when
# cross-building (PACKAGE_ARCH, see Makefile), for the target as well.
set -- --target "$(rustc --print host-tuple)"
if [ -n "${PACKAGE_ARCH:-}" ]; then
    set -- "$@" --target "$(dpkg-architecture -a "$PACKAGE_ARCH" -qDEB_HOST_GNU_CPU)-unknown-$(dpkg-architecture -a "$PACKAGE_ARCH" -qDEB_HOST_GNU_SYSTEM)"
fi
cargo fetch --locked "$@"
make packages
[ "$scope" = core ] && exit 0
# The DVD installer carries every TillyOS package: the app collections and
# ShellMate too (see docs/DEBIAN-INSTALLER.md).
make apps-packages
make shellmate-package
