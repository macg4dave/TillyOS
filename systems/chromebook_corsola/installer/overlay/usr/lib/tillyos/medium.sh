# shellcheck shell=sh
# Shared by the TillyOS d-i hooks (sourced; POSIX sh).
# Print the whole-disk device holding the partition whose PARTUUID is the
# firmware's kern_guid. Fail if it is missing or ambiguous (for example two
# copies of the installer), so callers can fail closed.
tillyos_medium() {
    guid=$(tr ' ' '\n' </proc/cmdline | sed -n 's/^kern_guid=//p' | tr A-F a-f)
    [ -n "$guid" ] || return 1
    # blkid's PARTUUID token is case-sensitive; kern_guid may be upper case.
    matches=$(blkid -t "PARTUUID=$guid" -o device) || return 1
    [ "$(printf '%s\n' "$matches" | wc -l)" -eq 1 ] || return 1
    [ -b "$matches" ] || return 1
    part=$(readlink -f "/sys/class/block/${matches##*/}")
    [ -f "$part/partition" ] || return 1
    printf '/dev/%s\n' "$(basename "$(dirname "$part")")"
}

# Match a numbered partition of the boot disk. A prefix cannot distinguish
# sda from sdaa, or mmcblk1 from mmcblk10.
tillyos_partition() {
    [ "$2" = "/dev/${2##*/}" ] &&
        [ "$(cat "/sys/class/block/${1##*/}/${2##*/}/partition" 2>/dev/null)" = "$3" ]
}
