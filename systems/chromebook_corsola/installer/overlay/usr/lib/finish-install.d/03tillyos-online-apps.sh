#!/bin/sh
# Finish the collections whose applications tasksel could not install: Office
# (LibreOffice is held back until the choice is known) and third-party
# applications (their repositories arrive with the collection). Both were only
# offered with a network. Not fatal: a lost connection leaves the desktop
# installed, and the applications can be added later.
# Runs before 04tillyos-vscode.sh removes the placeholder source code needs.
set -eu

# This pin is only for Debian Installer's task selection.
rm -f /target/etc/apt/preferences.d/tillyos-installer-held-back.pref

for collection in tillyos-apps-office tillyos-apps-extra; do
    # dpkg-query expands its format fields.
    # shellcheck disable=SC2016
    if ! status=$(in-target --pass-stdout dpkg-query -W -f='${db:Status-Status}' "$collection" 2>/dev/null) ||
       [ "$status" != installed ]; then
        continue
    fi
    if [ "$collection" = tillyos-apps-extra ]; then
        # Only the vendors' indexes; keep the ones already fetched.
        for source in google-chrome.sources tillyos-vscode.sources; do
            [ -e "/target/etc/apt/sources.list.d/$source" ] || continue
            log-output -t tillyos in-target apt-get \
                -o "Dir::Etc::sourcelist=sources.list.d/$source" \
                -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false \
                -o APT::Update::Error-Mode=any update ||
                logger -t tillyos "could not refresh $source"
        done
    fi
    # APT does not necessarily revisit missing recommendations of an installed
    # package. Resolve them from the collection's metadata.
    # shellcheck disable=SC2016
    recommendations=$(in-target --pass-stdout dpkg-query -W -f='${Recommends}' "$collection")
    [ -n "$recommendations" ] || continue
    log-output -t tillyos in-target apt-get -y --no-remove satisfy "$recommendations" ||
        logger -t tillyos "$collection applications not installed; later: sudo apt install --reinstall --install-recommends $collection"
done
