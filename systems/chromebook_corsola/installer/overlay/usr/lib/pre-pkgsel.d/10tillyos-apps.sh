#!/bin/sh
# Install the standard TillyOS desktop without a Software selection screen.
set -eu
. /usr/share/debconf/confmodule
db_get pkgsel/run_tasksel
[ "$RET" = true ] || exit 0
apt-install tasksel

# Debian's pkgsel runs tasksel with DEBIAN_TASKS_ONLY=1, so local .desc files
# are ignored. Filter Debian's own task list instead, always from the
# original: d-i reruns this step when the user goes back.
tasks=/target/usr/share/tasksel/descs/debian-tasks.desc
original=$tasks.tillyos-original
[ -f "$original" ] || cp "$tasks" "$original"
# Keep only tasks whose packages are on the medium. tasksel asks nothing when
# it has no task to show, and installs every task marked "install skip":
# - the standard system, the common desktop, GNOME and Xfce (with GDM and
#   LightDM), the SSH server, ShellMate and the game pack are always installed;
# - laptop support and the language tasks keep Debian's own tests, which
#   install them without a question where they apply. The desktops lose
#   Parent, so no task depends on a choice.
# TillyOS Software Centre offers all other software after installation.
filtered=$tasks.tillyos
keep_task() {
    case "$1" in
        desktop|gnome-desktop|xfce-desktop|ssh-server|laptop|standard) return 0 ;;
    esac
    [ "$2" = l10n ]
}
always_installed() {
    case "$1" in
        desktop|gnome-desktop|xfce-desktop|ssh-server|standard) return 0 ;;
    esac
    return 1
}
# Xfce's useful additions instead of the whole xfce4-goodies bundle
# (held-back.pref). dvd.rs puts the same ones on the medium. d-i reruns this
# step when the user goes back: add them once. labwc is the compositor of the
# Xfce (Wayland) session, which fails without it.
xfce_extras='labwc mate-polkit ristretto simple-scan thunar-archive-plugin xfce4-clipman-plugin xfce4-screenshooter xfce4-taskmanager xfce4-whiskermenu-plugin xfce4-xkb-plugin'
stanza=
task=
section=
flush() {
    if [ -n "$stanza" ] && keep_task "$task" "$section"; then
        printf '%s\n\n' "$stanza"
    fi
    stanza=
    task=
    section=
}
while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
        '') flush; continue ;;
        'Task: '*) task=${line#Task: } ;;
        'Section: '*) section=${line#Section: } ;;
        'Parent: desktop') continue ;;
        'Test-'*) ! always_installed "$task" || line='Test-new-install: install skip' ;;
    esac
    stanza=${stanza:+$stanza
}$line
    if [ "$line" = '  task-xfce-desktop' ]; then
        for extra in $xfce_extras; do
            stanza="$stanza
  $extra"
        done
    fi
done <"$original" >"$filtered"
flush >>"$filtered"
cat >>"$filtered" <<'EOF'
Task: shellmate
Relevance: 9
Description: ShellMate helpers for the Bash terminal
 System summaries, archive extraction and other helpers for interactive Bash.
Key:
  shellmate
Section: user
Test-new-install: install skip

Task: tillyos-games
Relevance: 9
Description: TillyOS Game Pack
 Small, friendly games starring Ruby and her cats.
Key:
  tillyos-games
Section: user
Test-new-install: install skip

EOF
# The installer's BusyBox grep has no whole-line or context options. Every
# task is installed or hidden by its own test: none may be shown or depend on
# another, and the TillyOS tasks are installed.
awk '
    /^Task: / { task = $2 }
    /^Parent: / { bad = 1 }
    /^Test-new-install: / && $0 != "Test-new-install: install skip" { bad = 1 }
    $0 == "Test-new-install: install skip" { installed[task] = 1 }
    END {
        exit !(!bad && installed["standard"] && installed["desktop"] &&
               installed["gnome-desktop"] && installed["xfce-desktop"] &&
               installed["ssh-server"] && installed["shellmate"] &&
               installed["tillyos-games"])
    }
' "$filtered"
# pkgsel continues to tasksel even if a hook fails. Publish the task list
# only after checking it.
mv "$filtered" "$tasks"

# Hold back recommendations the desktops do without while tasksel runs.
# finish-install.d/03tillyos-apps.sh removes this.
preferences=/target/etc/apt/preferences.d
mkdir -p "$preferences"
cp /usr/share/tillyos/installer/held-back.pref "$preferences/tillyos-installer-held-back.pref"
