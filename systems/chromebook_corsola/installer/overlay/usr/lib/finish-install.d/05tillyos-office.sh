#!/bin/sh
set -eu

# This pin is only for Debian Installer's task selection.
rm -f /target/etc/apt/preferences.d/tillyos-installer-office.pref

office=tillyos-apps-office
# dpkg-query expands its format fields.
# shellcheck disable=SC2016
if ! status=$(in-target --pass-stdout dpkg-query -W -f='${db:Status-Status}' "$office" 2>/dev/null) ||
   [ "$status" != installed ]; then
    exit 0
fi

# APT does not necessarily revisit missing recommendations of an installed
# package. Resolve them from the installed Office collection's metadata.
# shellcheck disable=SC2016
recommendations=$(in-target --pass-stdout dpkg-query -W -f='${Recommends}' "$office")
[ -n "$recommendations" ] || exit 0
log-output -t tillyos in-target apt-get -y --no-remove satisfy "$recommendations"
