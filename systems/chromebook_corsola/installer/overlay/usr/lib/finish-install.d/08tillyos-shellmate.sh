#!/bin/sh
# Install ShellMate (the shellmate package). It is on the DVD medium; with a
# network, the TillyOS APT archive (added by tillyos-archive, installed just
# before by 07tillyos-packages.sh) is refreshed first and may offer a newer
# release. APT updates it from then on. It loads into the interactive Bash
# shells of ordinary users; root and system accounts are left alone. Not
# fatal: without it the installation is plain Debian Bash, and
# `sudo apt install shellmate` adds it later.
set -u
# Keep the indexes for the other sources, including the DVD used by apt-install.
log-output -t tillyos in-target apt-get \
    -o Dir::Etc::sourcelist=sources.list.d/tillyos.sources \
    -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false \
    -o APT::Update::Error-Mode=any update ||
    logger -t tillyos "TillyOS archive refresh failed; installing shellmate from available sources"
if apt-install shellmate; then
    exit 0
fi
logger -t tillyos "shellmate was not installed; later: sudo apt install shellmate"
exit 0
