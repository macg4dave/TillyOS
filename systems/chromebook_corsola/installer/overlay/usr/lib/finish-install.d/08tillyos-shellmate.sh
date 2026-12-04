#!/bin/sh
# Install ShellMate (the shellmate package). It is on the DVD medium; with a
# network, the TillyOS APT archive (added by tillyos-archive, installed just
# before by 07tillyos-packages.sh) is refreshed first and may offer a newer
# release. APT updates it from then on. It loads into the interactive Bash
# shells of ordinary users; root and system accounts are left alone. Not
# fatal: without it the installation is plain Debian Bash, and
# `sudo apt install shellmate` adds it later.
set -u
log-output -t tillyos in-target apt-get update ||
    logger -t tillyos "APT sources unreachable; installing shellmate from the medium"
if apt-install shellmate; then
    exit 0
fi
logger -t tillyos "shellmate was not installed; later: sudo apt install shellmate"
exit 0
