#!/bin/sh
set -eu

# pre-pkgsel.d/10tillyos-apps.sh leaves this placeholder so that code adds
# Microsoft's repository without asking. code replaces it when it is installed;
# otherwise it is still the placeholder and goes.
vscode=/target/etc/apt/sources.list.d/vscode.sources
marker='# Added by the TillyOS installer: code replaces this file with its repository.'
if [ -f "$vscode" ] && [ "$(head -n 1 "$vscode")" = "$marker" ]; then
    rm -f "$vscode"
fi
