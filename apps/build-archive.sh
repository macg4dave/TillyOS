#!/bin/sh
# Build the signed TillyOS APT archive from .deb files:
#
#   apps/build-archive.sh PACKAGES_DIR OUTPUT_DIR KEY [PUBLISHED_URL]
#
# KEY is the fingerprint of a signing key in $GNUPGHOME. OUTPUT_DIR must not
# exist. With PUBLISHED_URL (the live archive), a version that is already
# published is reused byte for byte, and the build fails if the package at
# that version changed or is older: every change must reach users as an
# ordinary APT upgrade, so it needs a new debian/changelog version.
# Needs apt-utils (apt-ftparchive), gpg, curl and xz-utils.
set -eu
export LC_ALL=C

[ $# -ge 3 ] || {
    echo "usage: $0 PACKAGES_DIR OUTPUT_DIR KEY [PUBLISHED_URL]" >&2
    exit 2
}
packages=$1 out=$2 key=$3 published=${4:-}
suite=trixie component=main architectures=arm64

fail() {
    echo "build-archive: $*" >&2
    exit 1
}

[ ! -e "$out" ] || fail "$out already exists"
mkdir -p "$out/pool/$component"
work=$out/.work
mkdir "$work"

# Control files, md5sums and maintainer scripts: equal for equal packages
# even if the archive bytes differ (timestamps, compression).
identity() {
    mkdir "$work/identity"
    dpkg-deb --control "$1" "$work/identity"
    (cd "$work/identity" && for file in *; do echo "== $file"; cat "$file"; done)
    rm -r "$work/identity"
}

: >"$work/published"
if [ -n "$published" ]; then
    for arch in $architectures; do
        status=$(curl -sS -o "$work/index" -w '%{http_code}' \
            "$published/dists/$suite/$component/binary-$arch/Packages") ||
            fail "cannot reach $published"
        case $status in
            200 | 000) cat "$work/index" >>"$work/published" && echo >>"$work/published" ;;
            404) ;;
            *) fail "$published: HTTP $status" ;;
        esac
    done
fi

for deb in "$packages"/*.deb; do
    [ -f "$deb" ] || fail "no .deb files in $packages"
    name=$(dpkg-deb -f "$deb" Package)
    version=$(dpkg-deb -f "$deb" Version)
    live=$(awk -v p="$name" '
        $1 == "Package:" { name = $2 }
        $1 == "Version:" && name == p { print $2 }' "$work/published" | sort -u)
    target=$out/pool/$component/$(basename "$deb")
    for old in $live; do
        if dpkg --compare-versions "$version" lt "$old"; then
            fail "$name $version is older than the published $old"
        fi
    done
    filename=$(awk -v p="$name" -v v="$version" '
        $1 == "Package:" { name = $2 } $1 == "Version:" { version = $2 }
        $1 == "Filename:" && name == p && version == v { print $2; exit }' "$work/published")
    if [ -n "$filename" ]; then
        curl -fsS -o "$work/live.deb" "$published/$filename" || fail "cannot download $filename"
        if [ "$(identity "$deb")" != "$(identity "$work/live.deb")" ]; then
            fail "$name $version differs from the published package: add a new version to apps/debian/changelog"
        fi
        mv "$work/live.deb" "$target"
        echo "unchanged: $name $version"
    else
        cp "$deb" "$target"
        echo "new: $name $version"
    fi
done
rm -r "$work"

cd "$out"
for arch in $architectures; do
    dir=dists/$suite/$component/binary-$arch
    mkdir -p "$dir"
    apt-ftparchive --arch "$arch" packages "pool/$component" >"$dir/Packages"
    gzip -9nk "$dir/Packages"
    xz -k "$dir/Packages"
done
apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=TillyOS \
    -o APT::FTPArchive::Release::Label="TillyOS" \
    -o APT::FTPArchive::Release::Suite="$suite" \
    -o APT::FTPArchive::Release::Codename="$suite" \
    -o APT::FTPArchive::Release::Architectures="$architectures" \
    -o APT::FTPArchive::Release::Components="$component" \
    -o APT::FTPArchive::Release::Description="TillyOS application collections" \
    release "dists/$suite" >"dists/$suite/Release.new"
mv "dists/$suite/Release.new" "dists/$suite/Release"
gpg --batch --yes --local-user "$key" --digest-algo SHA512 \
    --clearsign -o "dists/$suite/InRelease" "dists/$suite/Release"
gpg --batch --yes --local-user "$key" --digest-algo SHA512 \
    --armor --detach-sign -o "dists/$suite/Release.gpg" "dists/$suite/Release"
gpg --batch --armor --export "$key" >tillyos-archive-keyring.asc
[ -s tillyos-archive-keyring.asc ] || fail "no public key for $key"
touch .nojekyll
echo "Signed $suite with $key."
