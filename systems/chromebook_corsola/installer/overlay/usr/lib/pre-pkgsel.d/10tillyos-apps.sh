#!/bin/sh
set -eu
. /usr/share/debconf/confmodule
db_get pkgsel/run_tasksel
[ "$RET" = true ] || exit 0

# Make the signed archive available before tasksel checks for the collections.
set -- /tillyos-packages/tillyos-archive_*.deb
[ -f "$1" ]
target_tmp=$(mktemp -d /target/tmp/tillyos-archive.XXXXXX)
trap 'rm -r -- "$target_tmp"' EXIT
chmod 755 "$target_tmp"
cp "$1" "$target_tmp/tillyos-archive.deb"
apt-install "${target_tmp#/target}/tillyos-archive.deb"
# The collections are on the DVD medium. With a network, refresh the TillyOS
# archive too; without one, the medium's copies are used.
if ! in-target apt-get update \
    -o Dir::Etc::sourcelist=sources.list.d/tillyos.sources \
    -o Dir::Etc::sourceparts=- \
    -o APT::Get::List-Cleanup=false; then
    logger -t tillyos "TillyOS archive unreachable; app collections come from the medium"
fi
apt-install tasksel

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
for task in desktop gnome-desktop xfce-desktop kde-desktop ssh-server standard; do
    grep -qx "Task: $task" "$filtered"
done
grep -A6 '^Task: ssh-server$' "$filtered" | grep -qx 'Test-new-install: mark show'
grep -A8 '^Task: standard$' "$filtered" | grep -qx 'Test-new-install: install skip'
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
