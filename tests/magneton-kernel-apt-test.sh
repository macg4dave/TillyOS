#!/bin/sh
# Run in a disposable Debian container. No real kernel packages are installed.
set -eu
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
arch=$(dpkg --print-architecture)
old=linux-image-7.3.4+deb13-arm64
new=linux-image-7.3.5+deb13-arm64
unreviewed=linux-image-7.3.6+deb13-arm64

package() {
    printf 'Package: %s\nVersion: %s\nArchitecture: %s\n' "$1" "$2" "$arch"
    printf 'Maintainer: Test <test@example.invalid>\nDescription: APT fixture\n'
    if [ -n "${3:-}" ]; then printf 'Depends: %s\n' "$3"; fi
}

installed() {
    package "$@"
    printf 'Status: install ok installed\n\n'
}

available() {
    package "$@"
    printf 'Filename: pool/%s_%s.deb\nSize: 1\n\n' "$1" "$2"
}

for origin in Debian TillyOS; do
    index="$root/$origin/dists/trixie/main/binary-$arch"
    mkdir -p "$index"
    : >"$index/Packages"
done
debian="$root/Debian/dists/trixie/main/binary-$arch/Packages"
tillyos="$root/TillyOS/dists/trixie/main/binary-$arch/Packages"
{
    available "$old" 2
    available "$new" 1
    available "$unreviewed" 1
    available linux-image-arm64 3 "$unreviewed"
    available ordinary-update 2
} >"$debian"
{
    available "$old" 1
    available linux-image-arm64 4 "$unreviewed"
} >"$tillyos"
{
    installed "$old" 1
    installed tillyos-kernel-magneton 1 "$old (= 1)"
    installed ordinary-update 1
} >"$root/status"

mkdir "$root/preferences.d" "$root/lists"
cp kernel/00-tillyos-magneton-kernel.pref "$root/preferences.d/"
for origin in Debian TillyOS; do
    printf 'deb [trusted=yes] file:%s/%s trixie main\n' "$root" "$origin"
done >"$root/sources.list"

apt_test() {
    apt-get -o "Dir::Etc::sourcelist=$root/sources.list" \
        -o Dir::Etc::sourceparts=- -o Dir::Etc::preferences=- \
        -o "Dir::Etc::preferencesparts=$root/preferences.d" \
        -o "Dir::State::lists=$root/lists" -o "Dir::State::status=$root/status" "$@"
}

update() {
    for origin in Debian TillyOS; do
        release="$root/$origin/dists/trixie"
        path="main/binary-$arch/Packages"
        {
            printf 'Origin: %s\nLabel: %s\nSuite: trixie\nCodename: trixie\n' "$origin" "$origin"
            printf 'Date: %s\nArchitectures: %s\nComponents: main\nSHA256:\n' "$(date -Ru)" "$arch"
            hash=$(sha256sum "$release/$path")
            printf ' %s %s %s\n' "${hash%% *}" "$(wc -c <"$release/$path")" "$path"
        } >"$release/Release"
    done
    apt_test update -qq
}

update
apt_test -s --with-new-pkgs upgrade >"$root/plan"
grep -q '^Inst ordinary-update ' "$root/plan"
if grep -Eq '^Inst (tillyos-kernel-magneton|linux-)' "$root/plan"; then
    cat "$root/plan"
    exit 1
fi
if apt_test -s install linux-image-arm64 >"$root/denied" 2>&1; then
    echo 'generic tracking package escaped the gate' >&2
    exit 1
fi
if apt_test -s install "$unreviewed" >"$root/denied" 2>&1; then
    echo 'unreviewed kernel escaped the gate' >&2
    exit 1
fi
cp "$root/status" "$root/baseline"
installed linux-image-arm64 1 "$old (= 1)" >>"$root/status"
apt_test -s remove linux-image-arm64 >"$root/plan"
grep -q '^Remv linux-image-arm64 ' "$root/plan"
if grep -Eq '^Remv (tillyos-kernel-magneton|linux-image-[0-9])' "$root/plan"; then
    cat "$root/plan"
    exit 1
fi
mv "$root/baseline" "$root/status"

{
    available "$new" 1
    available tillyos-kernel-magneton 2 "$new (= 1)"
} >>"$tillyos"
update
apt_test -s --with-new-pkgs upgrade >"$root/plan"
grep -Fq "Inst $new " "$root/plan"
grep -q '^Inst tillyos-kernel-magneton ' "$root/plan"
grep -q '^Inst ordinary-update ' "$root/plan"
if grep -Eq '^Remv |^Inst linux-image-7\.3\.(4|6)' "$root/plan"; then
    cat "$root/plan"
    exit 1
fi
