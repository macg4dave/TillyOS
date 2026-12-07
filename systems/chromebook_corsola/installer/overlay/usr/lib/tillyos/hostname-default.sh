#!/bin/sh
# Runs after the initrd and kernel-command-line preseeds have been loaded.
. /usr/share/debconf/confmodule

question=netcfg/get_hostname
db_fget "$question" seen && [ "$RET" = false ] || exit 0
db_get "$question" && [ "$RET" = tillyos ] || exit 0

# The kernel supplies a fresh UUID on each read. Keep plain tillyos if
# randomness is unavailable, and leave the question unseen for netcfg.
if read -r uuid </proc/sys/kernel/random/uuid; then
    case "${uuid%%-*}" in
        ????????)
            case "${uuid%%-*}" in
                *[!0-9a-f]*) ;;
                *) db_set "$question" "tillyos-$((0x${uuid%%-*}))" || true ;;
            esac
            ;;
    esac
fi
