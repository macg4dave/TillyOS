#!/bin/sh
# Run on native ARM64 in the disposable build container.
set -eu
bundle=$1
abi=$2
[ "$(dpkg --print-architecture)" = arm64 ]
export DEBIAN_FRONTEND=noninteractive
apt-get -o APT::Update::Error-Mode=any update -qq
apt-get install -y -qq --no-install-recommends dkms gcc openssl \
    "$bundle"/linux-base-*.deb "$bundle"/linux-headers-*.deb "$bundle"/linux-kbuild-*.deb
dpkg-deb -x "$bundle"/tillyos-kernel-magneton_*.deb /tmp/magneton
for tree in /tmp/magneton/usr/share/tillyos/dkms/*; do
    module=$(sed -n 's/^PACKAGE_NAME="\([^"]*\)"$/\1/p' "$tree/dkms.conf")
    version=$(sed -n 's/^PACKAGE_VERSION="\([^"]*\)"$/\1/p' "$tree/dkms.conf")
    [ -n "$module" ] && [ -n "$version" ] || exit 1
    dkms add "$tree"
    dkms build -m "$module" -v "$version" -k "$abi" --kernelsourcedir "/usr/src/linux-headers-$abi"
done
