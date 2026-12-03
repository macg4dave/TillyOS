#!/bin/sh
# Install, upgrade and remove the TillyOS branding packages and check that
# Debian's own mechanisms take effect and are fully reverted. Runs as root in
# a disposable Debian 13 container only (see the validate workflow):
#   docker run --rm -v "$PWD/build/packages:/packages:ro" \
#       -v "$PWD/tests:/tests:ro" debian:13-slim sh /tests/branding-package-test.sh
set -eu

[ -f /.dockerenv ] || [ -n "${TILLYOS_DISPOSABLE:-}" ] || {
    echo "Refusing to run outside a disposable container" >&2
    exit 1
}

fail() { echo "FAIL: $*" >&2; exit 1; }
expect() { [ "$2" = "$3" ] || fail "$1: expected '$3', got '$2'"; echo "ok: $1"; }
alt() { update-alternatives --query "$1" | sed -n 's/^Value: //p'; }
default() { GSETTINGS_BACKEND=memory gsettings get "$@"; }
user() { HOME=/root/user GSETTINGS_BACKEND=keyfile gsettings "$@"; }

branding=$(ls /packages/tillyos-branding_*_all.deb)
plymouth_theme=$(ls /packages/tillyos-plymouth-theme_*_all.deb)
wallpapers=$(ls /packages/tillyos-wallpapers_*_all.deb)
theme=/usr/share/desktop-base/tillyos-theme
dark="'file://$theme/wallpaper/contents/images_dark/1920x1080.svg'"

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends desktop-base plymouth \
    libglib2.0-bin gsettings-desktop-schemas >/dev/null

theme_before=$(alt desktop-theme)
logos_before=$(alt vendor-logos)
dark_before=$(default org.gnome.desktop.background picture-uri-dark)
accent_before=$(default org.gnome.desktop.interface accent-color)
plymouth_before=$(plymouth-set-default-theme)
user set org.gnome.desktop.background picture-uri "'file:///root/user/own.png'"

echo "== tillyos-branding install"
dpkg -i "$branding" >/dev/null
expect "desktop-theme" "$(alt desktop-theme)" "$theme"
expect "vendor-logos" "$(alt vendor-logos)" /usr/share/tillyos/vendor-logos
expect "desktop background" "$(readlink -f /usr/share/images/desktop-base/desktop-background)" \
    "$theme/wallpaper/contents/images/1920x1080.svg"
for link in /usr/share/images/desktop-base/desktop-background.xml \
    /usr/share/images/desktop-base/desktop-lockscreen.xml \
    /usr/share/images/desktop-base/login-background.svg \
    /usr/share/images/vendor-logos/logo-text-version-64.png; do
    target=$(readlink -f "$link")
    [ -f "$target" ] || fail "$link does not resolve"
    case "$target" in "$theme"/*|/usr/share/tillyos/*) ;; *) fail "$link -> $target";; esac
done
for xml in "$theme"/*/gnome-background.xml; do
    sed -n 's/.*<size[^>]*>\(.*\)<\/size>.*/\1/p' "$xml" | while read -r image; do
        [ -f "$image" ] || fail "$xml names missing $image"
    done
done
for dir in 64x64 128x128 256x256 scalable; do
    for variant in '' -symbolic -white; do
        ext=png; [ "$dir" = scalable ] && ext=svg
        link=/usr/share/icons/vendor/$dir/emblems/emblem-vendor$variant.$ext
        expect "$link" "$(readlink -f "$link")" "/usr/share/tillyos/emblems/$dir/emblem-tillyos$variant.$ext"
    done
done
expect "default dark wallpaper" "$(default org.gnome.desktop.background picture-uri-dark)" "$dark"
expect "default accent" "$(default org.gnome.desktop.interface accent-color)" "'purple'"
expect "user wallpaper kept" "$(user get org.gnome.desktop.background picture-uri)" "'file:///root/user/own.png'"
# Every file belongs to this package alone.
dpkg -L tillyos-branding | while read -r path; do
    [ -d "$path" ] && [ ! -L "$path" ] && continue
    owners=$(dpkg -S "$path" | cut -d: -f1)
    [ "$owners" = tillyos-branding ] || fail "$path is owned by: $owners"
done

echo "== upgrade keeps an administrator's choice"
update-alternatives --set desktop-theme /usr/share/desktop-base/emerald-theme >/dev/null
dpkg -i "$branding" >/dev/null
expect "manual desktop-theme kept" "$(alt desktop-theme)" /usr/share/desktop-base/emerald-theme
update-alternatives --auto desktop-theme
expect "automatic desktop-theme" "$(alt desktop-theme)" "$theme"

echo "== tillyos-branding removal"
dpkg -r tillyos-branding >/dev/null
expect "desktop-theme restored" "$(alt desktop-theme)" "$theme_before"
expect "vendor-logos restored" "$(alt vendor-logos)" "$logos_before"
expect "dark wallpaper restored" "$(default org.gnome.desktop.background picture-uri-dark)" "$dark_before"
expect "accent restored" "$(default org.gnome.desktop.interface accent-color)" "$accent_before"
expect "user wallpaper kept" "$(user get org.gnome.desktop.background picture-uri)" "'file:///root/user/own.png'"
if [ -e "$theme" ] || [ -e /usr/share/tillyos ]; then fail "files left after removal"; fi
[ -f "$(readlink -f /usr/share/images/vendor-logos/logo-text-version-64.png)" ] || fail "Debian logo missing"

# Debian's Plymouth initramfs hook, run into a scratch directory (no kernel
# or initramfs is built). It must copy the selected theme and succeed.
plymouth_hook() {
    rm -rf /tmp/initramfs
    mkdir /tmp/initramfs
    DESTDIR=/tmp/initramfs MODULES=list verbose=n version=none \
        /usr/share/initramfs-tools/hooks/plymouth >/tmp/plymouth-hook.log 2>&1 ||
        { cat /tmp/plymouth-hook.log >&2; fail "Plymouth initramfs hook failed"; }
}

echo "== tillyos-wallpapers"
user set org.gnome.desktop.background picture-uri "'file:///root/user/own.png'"
dpkg -i "$wallpapers" >/dev/null
list=/usr/share/gnome-background-properties/tillyos-wallpapers.xml
entries=$(grep -c '<wallpaper ' "$list")
[ "$entries" -gt 0 ] || fail "no wallpaper entries"
sed -n 's/.*<filename[^>]*>\(.*\)<\/filename[^>]*>.*/\1/p' "$list" | while read -r image; do
    [ -f "$image" ] || fail "$list names missing $image"
    dpkg -S "$image" | grep -q '^tillyos-wallpapers:' || fail "$image is not owned by tillyos-wallpapers"
done
echo "ok: $entries wallpaper entries resolve"
expect "wallpaper unchanged by install" "$(user get org.gnome.desktop.background picture-uri)" "'file:///root/user/own.png'"
expect "default dark wallpaper unchanged" "$(default org.gnome.desktop.background picture-uri-dark)" "$dark_before"
dpkg -r tillyos-wallpapers >/dev/null
if [ -e /usr/share/backgrounds/tillyos ] || [ -e "$list" ]; then fail "wallpapers left after removal"; fi
echo "ok: wallpapers removed"

echo "== tillyos-plymouth-theme"
apt-get install -y -qq --no-install-recommends initramfs-tools plymouth-label >/dev/null
dpkg -i "$plymouth_theme" >/dev/null
plymouth-set-default-theme --list | grep -qx tillyos || fail "theme not listed"
expect "not selected on install" "$(plymouth-set-default-theme)" "$plymouth_before"
plymouth-set-default-theme tillyos
expect "selected" "$(plymouth-set-default-theme)" tillyos
plymouth_hook
for file in tillyos.plymouth tillyos.script logo.png; do
    [ -f "/tmp/initramfs/usr/share/plymouth/themes/tillyos/$file" ] || fail "initramfs lacks $file"
done
[ -e "$(find /tmp/initramfs -name label-pango.so | head -n 1)" ] || fail "initramfs lacks the label plugin"
echo "ok: initramfs hook copies the theme and label plugin"
dpkg -i "$plymouth_theme" >/dev/null
expect "upgrade keeps selection" "$(plymouth-set-default-theme)" tillyos
dpkg -r tillyos-plymouth-theme >/dev/null
[ ! -e /usr/share/plymouth/themes/tillyos ] || fail "theme left after removal"
expect "removal falls back to the default theme" "$(plymouth-set-default-theme)" "$plymouth_before"
plymouth_hook
echo "ok: initramfs hook succeeds after removal"
plymouth-set-default-theme --reset

[ -z "$(dpkg --audit)" ] || fail "dpkg --audit reports problems"
echo "All branding package checks passed."
