#!/bin/sh
# Install, upgrade and remove the TillyOS desktop packages and check that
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
settings=$(ls /packages/tillyos-settings_*_"$(dpkg --print-architecture)".deb)
theme=/usr/share/desktop-base/tillyos-theme
plasma_wallpaper=/usr/share/wallpapers/TillyOS
dark="'file://$theme/wallpaper/contents/images_dark/1920x1080.svg'"

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq

echo "== tillyos-settings"
apt-get install -y -qq --no-install-recommends "$settings" xvfb xauth xdotool >/dev/null
autostart=/etc/xdg/autostart/org.tillyos.FirstRun.desktop
policy=/usr/share/polkit-1/actions/org.tillyos.settings.policy
[ -x /usr/bin/tillyos-settings ] || fail "Settings executable missing"
[ -f "$policy" ] || fail "Settings policy missing"
grep -Fxq 'Exec=tillyos-settings first-run' "$autostart" || fail "first-run autostart missing"
if grep -q '^AutostartCondition=' "$autostart"; then
    fail "autostart must let the wizard check the active desktop"
fi
mkdir -p /tmp/tillyos-settings-config/tillyos/first-run
touch /tmp/tillyos-settings-config/tillyos/first-run/desktop-xfce.done
XDG_CURRENT_DESKTOP=XFCE XDG_CONFIG_HOME=/tmp/tillyos-settings-config tillyos-settings first-run
# Start Settings before bringing in the branding packages and their dependencies.
# The child shell tracks its own Settings process.
# shellcheck disable=SC2016
xvfb-run -a sh -eu -c '
    SLINT_BACKEND=winit-software tillyos-settings &
    app=$!
    cleanup() { kill "$app" 2>/dev/null || true; }
    trap cleanup EXIT
    timeout 15 xdotool search --sync --onlyvisible --name "^TillyOS Settings$" >/dev/null
    kill -0 "$app"
'
dpkg --purge tillyos-settings >/dev/null
if [ -e "$autostart" ] || [ -e "$policy" ] || [ -e /usr/bin/tillyos-settings ]; then
    fail "Settings files left after purge"
fi
echo "ok: installed Settings honors the first-run stamp, opens under X11 and purges cleanly"

apt-get install -y -qq --no-install-recommends desktop-base plymouth \
    libglib2.0-bin gsettings-desktop-schemas >/dev/null

theme_before=$(alt desktop-theme)
logos_before=$(alt vendor-logos)
plasma_default_before=$(alt desktop-plasma5-wallpaper)
grub_before=$(readlink -f /usr/share/images/desktop-base/desktop-grub.png)
grub_script_before=$(readlink -f /usr/share/desktop-base/grub_background.sh)
release_before=$(sha256sum /etc/os-release /usr/lib/os-release /etc/debian_version)
light_before=$(default org.gnome.desktop.background picture-uri)
dark_before=$(default org.gnome.desktop.background picture-uri-dark)
accent_before=$(default org.gnome.desktop.interface accent-color)
plymouth_before=$(plymouth-set-default-theme)
user set org.gnome.desktop.background picture-uri "'file:///root/user/own.png'"
user set org.gnome.desktop.background picture-uri-dark "'file:///root/user/own-dark.png'"
user set org.gnome.desktop.interface accent-color "'green'"

check_user_preferences() {
    expect "user wallpaper kept" "$(user get org.gnome.desktop.background picture-uri)" "'file:///root/user/own.png'"
    expect "user dark wallpaper kept" "$(user get org.gnome.desktop.background picture-uri-dark)" "'file:///root/user/own-dark.png'"
    expect "user accent kept" "$(user get org.gnome.desktop.interface accent-color)" "'green'"
}

echo "== tillyos-branding install"
dpkg -i "$branding" >/dev/null
expect "desktop-theme" "$(alt desktop-theme)" "$theme"
expect "vendor-logos" "$(alt vendor-logos)" /usr/share/tillyos/vendor-logos
expect "Plasma's DebianTheme follows desktop-theme" "$(readlink -f /usr/share/wallpapers/DebianTheme)" "$theme/wallpaper"
expect "Plasma can select TillyOS by name" "$(readlink -f "$plasma_wallpaper")" "$theme/wallpaper"
for file in metadata.json contents/images/1920x1080.svg contents/images_dark/1920x1080.svg; do
    [ -f "$plasma_wallpaper/$file" ] || fail "Plasma wallpaper package lacks $file"
done
expect "Debian GRUB background kept" "$(readlink -f /usr/share/images/desktop-base/desktop-grub.png)" "$grub_before"
expect "Debian GRUB script kept" "$(readlink -f /usr/share/desktop-base/grub_background.sh)" "$grub_script_before"
expect "Debian identification kept" "$(sha256sum /etc/os-release /usr/lib/os-release /etc/debian_version)" "$release_before"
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
expect "default light wallpaper follows desktop-base" "$(default org.gnome.desktop.background picture-uri)" "$light_before"
expect "default accent" "$(default org.gnome.desktop.interface accent-color)" "'purple'"
check_user_preferences
# Every file belongs to this package alone.
dpkg -L tillyos-branding | while read -r path; do
    [ -d "$path" ] && [ ! -L "$path" ] && continue
    owners=$(dpkg -S "$path" | cut -d: -f1)
    [ "$owners" = tillyos-branding ] || fail "$path is owned by: $owners"
done

echo "== upgrade keeps an administrator's choice"
update-alternatives --set desktop-theme /usr/share/desktop-base/emerald-theme >/dev/null
update-alternatives --set vendor-logos "$logos_before" >/dev/null
dpkg -i "$branding" >/dev/null
expect "manual desktop-theme kept" "$(alt desktop-theme)" /usr/share/desktop-base/emerald-theme
expect "manual vendor-logos kept" "$(alt vendor-logos)" "$logos_before"
expect "Plasma's DebianTheme follows the manual choice" "$(readlink -f /usr/share/wallpapers/DebianTheme)" \
    /usr/share/desktop-base/emerald-theme/wallpaper
expect "TillyOS stays selectable in Plasma" "$(readlink -f "$plasma_wallpaper")" "$theme/wallpaper"
check_user_preferences
update-alternatives --auto desktop-theme
update-alternatives --auto vendor-logos
expect "automatic desktop-theme" "$(alt desktop-theme)" "$theme"

echo "== tillyos-branding removal"
dpkg -r tillyos-branding >/dev/null
expect "desktop-theme restored" "$(alt desktop-theme)" "$theme_before"
expect "vendor-logos restored" "$(alt vendor-logos)" "$logos_before"
expect "Plasma wallpaper alternative restored" "$(alt desktop-plasma5-wallpaper)" "$plasma_default_before"
if [ -e "$plasma_wallpaper" ] || [ -L "$plasma_wallpaper" ]; then
    fail "TillyOS Plasma wallpaper link left after removal"
fi
expect "dark wallpaper restored" "$(default org.gnome.desktop.background picture-uri-dark)" "$dark_before"
expect "accent restored" "$(default org.gnome.desktop.interface accent-color)" "$accent_before"
check_user_preferences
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
echo "All desktop package checks passed."
