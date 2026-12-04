#!/bin/sh
# Stage the exact ABI from the installer lock and its reviewed DVD packages.
set -eu
[ "$#" = 2 ] || { echo "usage: $0 PACKAGES_DIR OUTPUT_DIR" >&2; exit 2; }
packages=$1
out=$2
installer=systems/chromebook_corsola/installer
abi=$(jq -er .abi "$installer/kernel.lock.json")
version=$(jq -er .version "$installer/kernel.lock.json")
release=$(dpkg-parsechangelog -S Version)
meta="tillyos-kernel-magneton_${release#*:}_arm64.deb"
archive="tillyos-archive_${release#*:}_all.deb"
mkdir "$out"
cp "$packages/$meta" "$packages/$archive" "$out/"

depends=$(dpkg-deb -f "$out/$meta" Depends)
common=${abi%-arm64}
for name in "linux-image-$abi" "linux-modules-$abi" "linux-headers-$abi" "linux-kbuild-$common"; do
    case "$depends" in
        *"$name (= $version)"*) ;;
        *) echo "metapackage and kernel lock disagree for $name" >&2; exit 1 ;;
    esac
done
contents=$(mktemp -d)
trap 'rm -r -- "$contents"' EXIT
dpkg-deb -x "$out/$meta" "$contents"
for config in "$contents"/usr/share/tillyos/dkms/*/dkms.conf; do
    pattern=$(sed -n 's/^BUILD_EXCLUSIVE_KERNEL="\([^"]*\)"$/\1/p' "$config")
    if [ -z "$pattern" ] || ! printf '%s\n' "$abi" | grep -Eq "$pattern"; then
        echo "$config does not cover kernel ABI $abi" >&2
        exit 1
    fi
done
mirror=$(jq -er .base_url "$installer/dvd-packages.lock.json")
for name in "linux-base-$abi" "linux-binary-$abi" \
    "linux-image-$abi" "linux-modules-$abi" "linux-headers-$abi" \
    "linux-headers-$common-common" "linux-kbuild-$common"; do
    entry=$(jq -er --arg name "$name" --arg version "$version" '
        [.packages[] | select(.package == $name and .version == $version)]
        | if length == 1 then .[0] else error("missing or duplicate kernel package: " + $name) end
    ' "$installer/dvd-packages.lock.json")
    path=$(printf '%s\n' "$entry" | jq -er .filename)
    hash=$(printf '%s\n' "$entry" | jq -er .sha256)
    target="$out/${path##*/}"
    if [ -n "${KERNEL_PACKAGE_CACHE:-}" ] && [ -f "$KERNEL_PACKAGE_CACHE/${path##*/}" ]; then
        cp "$KERNEL_PACKAGE_CACHE/${path##*/}" "$target"
    else
        curl -fsSL --retry 3 -o "$target" "${mirror%/}/$path"
    fi
    printf '%s  %s\n' "$hash" "$target" | sha256sum -c -
    [ "$(dpkg-deb -f "$target" Package)" = "$name" ]
    [ "$(dpkg-deb -f "$target" Version)" = "$version" ]
done
(
    cd "$out"
    sha256sum -- *.deb >SHA256SUMS
)
