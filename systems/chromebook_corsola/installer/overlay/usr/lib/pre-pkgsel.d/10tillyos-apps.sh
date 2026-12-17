#!/bin/sh
set -eu
. /usr/share/debconf/confmodule
selection=/target/var/lib/tillyos-apps/selection
rm -f "$selection"
db_get pkgsel/run_tasksel
[ "$RET" = true ] || exit 0

apt-install tasksel

# Skip uses only the medium. For other installations, offer KDE and
# optional downloads only if Debian is reachable. The finish hook adds
# the normal sources for first boot in either case.
online=false
if ! db_get netcfg/enable || [ "$RET" != false ]; then
    . /usr/lib/tillyos/debian-sources.sh
    online=true
    if [ -e "$debian_sources" ] &&
       ! log-output -t tillyos in-target apt-get \
           -o Dir::Etc::sourcelist=sources.list.d/debian.sources \
           -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false \
           -o Acquire::Retries=1 -o Acquire::https::Timeout=20 \
           -o APT::Update::Error-Mode=any update; then
        online=false
        # Install from the medium only; 09tillyos-debian-sources.sh adds it again.
        rm -f "$debian_sources"
        logger -t tillyos "Debian's archive is not reachable: offering only the software on the medium"
    fi
fi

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
# A second visit may have different connectivity. Always filter the original.
original=$tasks.tillyos-original
[ -f "$original" ] || cp "$tasks" "$original"
# The installer offers only GNOME, Xfce and the SSH server, and with a network
# KDE Plasma and the TillyOS collections. Keep the tasks tasksel
# selects by itself (standard utilities with the SSH client, laptop and
# language support), with standard installed without a checkbox; drop every
# other task. TillyOS installs the SSH server by default (Debian marks it only
# on servers); it can still be unselected.
filtered=$tasks.tillyos
keep_task() {
    case "$1" in
        desktop|gnome-desktop|xfce-desktop|ssh-server|laptop|standard) return 0 ;;
        kde-desktop) [ "$online" = true ]; return ;;
    esac
    [ "$2" = l10n ]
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
        'Test-new-install: '*) [ "$task" != standard ] || line='Test-new-install: install skip' ;;
        'Test-server: '*) [ "$task" != ssh-server ] || line='Test-new-install: mark show' ;;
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
# The installer's BusyBox grep has no whole-line or context options.
awk -v online="$online" '
    /^Task: / { task = $2; seen[task] = 1 }
    task == "ssh-server" && $0 == "Test-new-install: mark show" { ssh = 1 }
    task == "standard" && $0 == "Test-new-install: install skip" { standard = 1 }
    END {
        exit !(seen["desktop"] && seen["gnome-desktop"] && seen["xfce-desktop"] &&
               (online != "true" || seen["kde-desktop"]) && ssh && standard)
    }
' "$filtered"
if [ "$online" = true ]; then
    # Keep optional downloads out of tasksel's desktop transaction. The
    # finish hook can retry each group independently after a mirror outage.
    catalogue=/usr/share/tillyos/installer
    debconf-loadtemplate tillyos "$catalogue/apps.templates"
    ask() {
        db_input high "$1" || true
        db_go || return 1
        db_get "$1"
    }
    mkdir -p "${selection%/*}"
    if ask tillyos/profile; then
        case "$RET" in
            Recommended)
                awk '/^\*/ {print substr($1,2)}' "$catalogue/apps.map" >"$selection"
                ;;
            Custom)
                if ask tillyos/subjects; then
                    subjects=$RET
                    for subject in $(printf '%s' "$subjects" | tr 'A-Z,' 'a-z '); do
                        ask "tillyos/groups-$subject" || continue
                        # Match full labels, including spaces. Only catalogue
                        # identifiers are passed to the privileged installer.
                        awk -F '\t' -v choices="$RET" '
                            BEGIN { n = split(choices, list, /, */) }
                            { for (i=1; i<=n; i++) if ($2 == list[i]) {
                                sub(/^\*/, "", $1); print $1
                            } }
                        ' "$catalogue/apps.map" >>"$selection"
                    done
                fi
                ;;
        esac
    fi
fi
mv "$filtered" "$tasks"

# Hold back recommendations the desktops do without, while tasksel runs.
# 03tillyos-online-apps.sh removes this and completes the chosen collections.
preferences=/target/etc/apt/preferences.d
mkdir -p "$preferences"
cp /usr/share/tillyos/installer/held-back.pref "$preferences/tillyos-installer-held-back.pref"
