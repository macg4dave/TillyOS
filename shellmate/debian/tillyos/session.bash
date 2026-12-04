# shellcheck shell=bash
# Load ShellMate into an ordinary user's interactive Bash. /etc/bash.bashrc
# (from the shellmate package) sources this for every interactive Bash,
# login or not, before the user's ~/.bashrc, so personal settings still win.
#
# Never for scripts, non-interactive or POSIX-mode shells, TERM=dumb (Emacs
# TRAMP and similar), or accounts below SHELLMATE_MIN_UID (root, system and
# service accounts). In order, the first that applies decides:
#   SHELLMATE=0 or SHELLMATE=1 in the environment       this shell only
#   ~/.bash_profile links to a personal ShellMate        that one is used
#   ~/.config/shellmate/disabled or .../enabled exists   that user
#   SHELLMATE_DEFAULT in /etc/default/shellmate          everyone else
# If ShellMate is missing or fails, Bash carries on as usual.

__shellmate_wanted() {
    local SHELLMATE_DEFAULT=enabled SHELLMATE_MIN_UID=1000 config target
    [[ $- == *i* ]] || return 1
    ! shopt -oq posix || return 1
    if [[ -r /etc/default/shellmate ]]; then
        # shellcheck source=/dev/null
        . /etc/default/shellmate
    fi
    case ${SHELLMATE-} in
        0 | no | off | false) return 1 ;;
        1 | yes | on | true) return 0 ;;
    esac
    [[ ${TERM-} != dumb && -n ${HOME-} && -d $HOME ]] || return 1
    [[ $SHELLMATE_MIN_UID =~ ^[0-9]+$ ]] || SHELLMATE_MIN_UID=1000
    ((EUID >= SHELLMATE_MIN_UID && EUID != 65534)) || return 1
    # ShellMate's own installer links ~/.bash_profile to a personal copy
    # (~/.shellmate or a checkout), which ~/.bashrc then loads: don't load a
    # second one. Upstream keeps this layout stable for this check.
    if [[ -L $HOME/.bash_profile ]]; then
        target=$(readlink -f -- "$HOME/.bash_profile" 2>/dev/null) || target=
        [[ -z $target || ! -r ${target%/*}/profile.d/10-common.sh ]] || return 1
    fi
    config=${XDG_CONFIG_HOME:-$HOME/.config}/shellmate
    [[ ! -e $config/disabled ]] || return 1
    [[ -e $config/enabled || $SHELLMATE_DEFAULT == enabled ]]
}

if [[ -r /usr/share/shellmate/shellmate.bash ]] && __shellmate_wanted; then
    unset -f __shellmate_wanted
    # At top level, not in a function, so ShellMate's declarations stay global.
    # shellcheck source=/dev/null
    . /usr/share/shellmate/shellmate.bash
    # Shows that this shell loaded the system ShellMate.
    # shellcheck disable=SC2034
    SHELLMATE_SYSTEM=/usr/share/shellmate
fi
unset -f __shellmate_wanted
