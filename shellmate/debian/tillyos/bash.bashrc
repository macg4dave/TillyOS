# shellcheck shell=bash disable=SC1091
# /etc/bash.bashrc: system-wide file for interactive Bash shells, from the
# shellmate package. Do not edit: it is replaced on upgrade.
#
# Debian's own file is /etc/bash.bashrc.distrib (diverted by shellmate) and
# runs first, unchanged: make local changes there. Then interactive shells
# of ordinary users load ShellMate; see /etc/default/shellmate. Removing the
# shellmate package puts Debian's file back here.

if [ -r /etc/bash.bashrc.distrib ]; then
    . /etc/bash.bashrc.distrib
fi

if [ -r /usr/share/shellmate/session.bash ]; then
    . /usr/share/shellmate/session.bash
fi
