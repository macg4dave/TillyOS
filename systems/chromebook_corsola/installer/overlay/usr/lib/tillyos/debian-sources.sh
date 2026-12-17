# shellcheck shell=sh
# Sourced by pre-pkgsel.d/10tillyos-apps.sh and
# finish-install.d/09tillyos-debian-sources.sh: give the target Debian's
# archive, updates and security updates.

debian_sources=/target/etc/apt/sources.list.d/debian.sources
default_debian_sources() {
    keyring=/usr/share/keyrings/debian-archive-keyring.gpg
    printf '%s\n' \
        'Types: deb' 'URIs: https://deb.debian.org/debian/' 'Suites: trixie trixie-updates' \
        'Components: main non-free-firmware' "Signed-By: $keyring" '' \
        'Types: deb' 'URIs: https://security.debian.org/debian-security/' 'Suites: trixie-security' \
        'Components: main non-free-firmware' "Signed-By: $keyring"
}

# A previous visit may have enabled the archive. The finish hook can
# recreate the defaults, but cannot restore a custom preseeded archive.
disable_default_debian_sources() {
    if [ -f "$debian_sources" ] && [ ! -L "$debian_sources" ] &&
       [ "$(cat "$debian_sources")" = "$(default_debian_sources)" ]; then
        rm -f "$debian_sources"
    fi
}

enable_debian_sources() {
    # Defer translations and AppStream until 93tillyos-cleanup.sh runs.
    mkdir -p /target/etc/apt/apt.conf.d /target/etc/apt/sources.list.d
    {
        printf '%s\n' 'Acquire::Languages "none";'
        for target in DEP-11 DEP-11-icons-small DEP-11-icons DEP-11-icons-large \
            DEP-11-icons-hidpi DEP-11-icons-large-hidpi; do
            printf 'Acquire::IndexTargets::deb::%s::DefaultEnabled "false";\n' "$target"
        done
    } >/target/etc/apt/apt.conf.d/99tillyos-installer-no-appstream

    # A preseeded network mirror already provides these.
    [ ! -e "$debian_sources" ] || return 0
    if grep -Eq '^[[:space:]]*deb[[:space:]]+(\[[^]]*\][[:space:]]+)?https?://' \
        /target/etc/apt/sources.list 2>/dev/null; then
        return 0
    fi
    # HTTPS needs the CA bundle; it comes from the medium.
    apt-install ca-certificates || logger -t tillyos "ca-certificates not installed"
    default_debian_sources >"$debian_sources"
    logger -t tillyos "Added Debian trixie, updates and security sources"
}
