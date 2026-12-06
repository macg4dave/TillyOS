#!/bin/sh
set -eu
. /usr/share/debconf/confmodule
db_get pkgsel/run_tasksel
[ "$RET" = true ] || exit 0

# Both tasksel and the collections are available from the DVD.
apt-install tasksel

# Visual Studio Code (the extra collection) updates from Microsoft's
# repository. Its package asks whether to add it, at high priority, which
# stopped the installation, and the preseeded answer is not used. code adds the
# repository without asking when this file exists, and needs gpg for the key.
# 04tillyos-vscode.sh removes the file if code was not installed.
apt-install gpg
vscode=/target/etc/apt/sources.list.d/vscode.sources
if [ ! -e "$vscode" ]; then
    mkdir -p "${vscode%/*}"
    echo '# Added by the TillyOS installer: code replaces this file with its repository.' >"$vscode"
fi

# Debian's pkgsel runs tasksel with DEBIAN_TASKS_ONLY=1, so local .desc files
# are ignored on the Software selection screen.
tasks=/target/usr/share/tasksel/descs/debian-tasks.desc
[ -f "$tasks" ]
# The installer offers only GNOME, Xfce, KDE Plasma, the SSH server and the
# TillyOS collections; the medium carries all of them. Keep the tasks tasksel
# selects by itself (standard utilities with the SSH client, laptop and
# language support), with standard installed without a checkbox; drop every
# other task. TillyOS installs the SSH server by default (Debian marks it only
# on servers); it can still be unselected.
filtered=$tasks.tillyos
keep_task() {
    case "$1" in
        desktop|gnome-desktop|xfce-desktop|kde-desktop|ssh-server|laptop|standard) return 0 ;;
    esac
    [ "$2" = l10n ]
}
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
        'Test-new-install: '*) [ "$task" != standard ] || line='Test-new-install: install skip' ;;
        'Test-server: '*) [ "$task" != ssh-server ] || line='Test-new-install: mark show' ;;
    esac
    stanza=${stanza:+$stanza
}$line
done <"$tasks" >"$filtered"
flush >>"$filtered"
# The installer's BusyBox grep has no whole-line or context options.
awk '
    /^Task: / { task = $2; seen[task] = 1 }
    task == "ssh-server" && $0 == "Test-new-install: mark show" { ssh = 1 }
    task == "standard" && $0 == "Test-new-install: install skip" { standard = 1 }
    END {
        exit !(seen["desktop"] && seen["gnome-desktop"] && seen["xfce-desktop"] &&
               seen["kde-desktop"] && ssh && standard)
    }
' "$filtered"
cat /usr/share/tillyos/installer/tillyos-apps.desc >>"$filtered"
mv "$filtered" "$tasks"

# Debian desktop tasks recommend LibreOffice. Leave recommendations on for
# everything else and defer LibreOffice until the Office choice is known.
preferences=/target/etc/apt/preferences.d
mkdir -p "$preferences"
cat > "$preferences/tillyos-installer-office.pref" <<'EOF'
Package: libreoffice*
Pin: version *
Pin-Priority: -1
EOF
