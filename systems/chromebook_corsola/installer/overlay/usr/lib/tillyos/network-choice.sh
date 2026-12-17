#!/bin/sh
# debconf's db_go takes no arguments; shellcheck reads its "$@" as unused.
# shellcheck disable=SC2119
# After anna loads the installer components and before netcfg starts.
set -eu
. /usr/share/debconf/confmodule

# anna has now installed netcfg's templates. Its DHCP and static paths
# overwrite get_hostname from the network unless hostname has a value.
# Keep an explicit hostname and leave the editable question's seen flag alone.
if db_get netcfg/hostname && [ -z "$RET" ] && db_get netcfg/get_hostname && [ -n "$RET" ]; then
    db_set netcfg/hostname "$RET" || true
fi

# Respect unattended installations, including the QEMU interface preseed.
if db_fget netcfg/choose_interface seen && [ "$RET" = true ]; then
    exit 0
fi
if db_get netcfg/enable && [ "$RET" = false ]; then
    exit 0
fi

debconf-loadtemplate tillyos /usr/share/tillyos/installer/network.templates
db_settitle tillyos/network-title
ask() {
    db_input critical "$1" || {
        [ "$?" -eq 30 ] && exit 0
        exit 1
    }
}
case "${DEBIAN_FRONTEND:-}" in
    gtk|newt)
        # cdebconf creates the secondary button from this template for each
        # screen. Restore its translated label before handing back to d-i.
        db_capb backup
        db_register tillyos/skip debconf/button-goback
        restore_button() {
            db_register debconf/button-goback debconf/button-goback
            db_capb
        }
        trap restore_button EXIT
        ask tillyos/network
        result=0
        db_go || result=$?
        case "$result" in
            0) exit 0 ;;
            30) ;; # Skip
            *) exit "$result" ;;
        esac
        ;;
    *)
        # The serial text frontend has no action buttons.
        ask tillyos/network-choice
        db_go || exit 10
        db_get tillyos/network-choice
        [ "$RET" = Skip ] || exit 0
        ;;
esac

# Debian still asks for the hostname and writes the local hosts file.
db_set netcfg/enable false
db_set clock-setup/ntp false
db_fset clock-setup/ntp seen true
