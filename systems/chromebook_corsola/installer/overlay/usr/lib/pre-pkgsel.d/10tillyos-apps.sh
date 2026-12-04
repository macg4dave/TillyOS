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
if ! grep -qx 'Task: tillyos-apps-internet' "$tasks"; then
    printf '\n\n' >> "$tasks"
    cat /usr/share/tillyos/installer/tillyos-apps.desc >> "$tasks"
fi
# TillyOS installs the SSH server by default (openssh-server enables it);
# Debian marks it only on servers. It can still be unselected.
sed -i '/^Task: ssh-server$/,/^$/s/^Test-server: .*/Test-new-install: mark show/' "$tasks"
grep -A6 '^Task: ssh-server$' "$tasks" | grep -qx 'Test-new-install: mark show'

# Debian desktop tasks recommend LibreOffice. Leave recommendations on for
# everything else and defer LibreOffice until the Office choice is known.
preferences=/target/etc/apt/preferences.d
mkdir -p "$preferences"
cat > "$preferences/tillyos-installer-office.pref" <<'EOF'
Package: libreoffice*
Pin: version *
Pin-Priority: -1
EOF
