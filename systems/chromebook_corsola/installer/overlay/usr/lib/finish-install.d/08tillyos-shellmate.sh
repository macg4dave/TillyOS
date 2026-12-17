#!/bin/sh
# Update ShellMate (the shellmate package) when it was selected on the
# Software selection screen, where tasksel installed it from the DVD medium.
# With a network, the TillyOS APT archive (added by tillyos-archive, installed
# just before by 07tillyos-packages.sh) is refreshed first and may offer a
# newer release. APT updates it from then on. It loads into the interactive
# Bash shells of ordinary users; root and system accounts are left alone. Not
# fatal: without it the installation is plain Debian Bash, and
# `sudo apt install shellmate` adds it later.
set -u
if [ ! -e /target/var/lib/dpkg/info/shellmate.list ]; then
    logger -t tillyos "shellmate was not selected; later: sudo apt install shellmate"
    exit 0
fi
# Skip is an explicit choice to use the medium, even if an interface is up.
. /usr/share/debconf/confmodule
if db_get netcfg/enable && [ "$RET" = false ]; then
    exit 0
fi
# Keep the indexes for the other sources, including the DVD used by apt-install.
log-output -t tillyos in-target apt-get \
    -o Dir::Etc::sourcelist=sources.list.d/tillyos.sources \
    -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false \
    -o APT::Update::Error-Mode=any update ||
    logger -t tillyos "TillyOS archive refresh failed; keeping shellmate from the medium"
if apt-install shellmate; then
    exit 0
fi
logger -t tillyos "shellmate was not updated; later: sudo apt upgrade"
exit 0
