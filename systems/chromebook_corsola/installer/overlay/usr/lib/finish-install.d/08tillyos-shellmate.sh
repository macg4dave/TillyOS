#!/bin/sh
# Install ShellMate (the shellmate package) from the TillyOS APT archive,
# which tillyos-archive, installed just before by 07tillyos-packages.sh, has
# added to the target's sources. APT updates it from then on. It loads into
# the interactive Bash shells of ordinary users; root and system accounts are
# left alone. Not fatal: if the archive cannot be reached, the installation
# is plain Debian Bash, and `sudo apt install shellmate` adds it later.
set -u
if log-output -t tillyos in-target apt-get update && apt-install shellmate; then
    exit 0
fi
logger -t tillyos "shellmate was not installed (TillyOS archive unreachable); later: sudo apt install shellmate"
exit 0
