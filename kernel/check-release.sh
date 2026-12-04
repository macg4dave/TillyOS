#!/bin/sh
set -eu

reviewed=$(jq -er .version systems/chromebook_corsola/installer/kernel.lock.json)
release=$(dpkg-parsechangelog -S Version)
versions=$(docker run --rm -v "$PWD/apps/keys/tillyos-archive-keyring.asc:/tillyos.asc:ro" \
    debian:trixie-slim sh -ec '
    printf "%s\n" "deb http://deb.debian.org/debian trixie-backports main" >/etc/apt/sources.list.d/backports.list
    apt-get -o APT::Update::Error-Mode=any update -qq
    apt-get install -y -qq --no-install-recommends ca-certificates >&2
    printf "%s\n" "deb [signed-by=/tillyos.asc] https://macg4dave.github.io/TillyOS trixie main" >/etc/apt/sources.list.d/tillyos.list
    apt-get -o APT::Update::Error-Mode=any update -qq
    apt-cache madison linux-image-arm64 tillyos-kernel-magneton
')
newest=$(printf '%s\n' "$versions" | awk '$1 == "linux-image-arm64" && /trixie-backports/ { print $3; exit }')
published=$(printf '%s\n' "$versions" | awk '$1 == "tillyos-kernel-magneton" && /macg4dave.github.io/ { print $3; exit }')
test -n "$newest"
printf 'Reviewed kernel: %s\n\nDebian backports: %s\n\nPublished metapackage: %s\n' \
    "$reviewed" "$newest" "${published:-none}" >>"$GITHUB_STEP_SUMMARY"
if dpkg --compare-versions "$newest" gt "$reviewed"; then
    echo "::notice::Debian backports kernel $newest requires an updated lock and hardware fixes on main."
fi
if [ -z "$published" ] || dpkg --compare-versions "$release" gt "$published"; then
    echo 'build=true' >>"$GITHUB_OUTPUT"
fi
