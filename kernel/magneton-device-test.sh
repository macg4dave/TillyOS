#!/bin/sh
# Run on the dedicated Magneton as root, from the LAN controller.
set -eu

action=$1
abi=$2
case "$abi" in *[!a-zA-Z0-9+.-]*|'') exit 2 ;; esac
grep -zFxq google,steelix /proc/device-tree/compatible
boot_guid=$(sed -n 's/.*kern_guid=\([^ ]*\).*/\1/p' /proc/cmdline)
boot_slot=$(readlink -e "/dev/disk/by-partuuid/$boot_guid")
[ -b "$boot_slot" ]
dropin=/etc/systemd/system/depthcharge-tools.service.d/90-tillyos-test-rollback.conf

case "$action" in
    prepare)
        stage=$3
        version=$4
        source=/etc/apt/sources.list.d/tillyos-magneton-test.list
        repository=/srv/tillyos-magneton-test
        [ ! -e "$source" ] && [ ! -e "$repository" ]
        # Keep the staging source scoped to this APT transaction.
        install -d -m 0755 "$repository"
        trap 'rm -f "$source"; rm -r "$repository"' EXIT
        tar -xf "$stage" -C "$repository"
        chmod -R a+rX "$repository"
        printf 'deb [signed-by=%s/tillyos-archive-keyring.asc] file:%s trixie main\n' \
            "$repository" "$repository" >"$source"
        export DEBIAN_FRONTEND=noninteractive
        apt-get -o APT::Update::Error-Mode=any update
        if dpkg-query -W -f="\${db:Status-Abbrev}" tillyos-kernel-magneton 2>/dev/null | grep -q '^ii'; then
            apt-get -y upgrade --with-new-pkgs
        else
            apt-get -y install "tillyos-kernel-magneton=$version" linux-base-arm64- \
                linux-image-arm64- linux-modules-arm64- linux-headers-arm64-
        fi
        [ "$(dpkg-query -W -f="\${Version}" tillyos-kernel-magneton)" = "$version" ]
        rm -f /etc/apt/preferences.d/tillyos-kernel-backports
        depthchargectl write "$abi"
        depthchargectl list
        depthchargectl list | awk -v current="$boot_slot" '
            $4 == current && $1 == 1 { fallback = 1 }
            $4 != current && $1 == 0 && $2 > 0 && $3 == 1 { trial = 1 }
            END { exit !(fallback && trial) }'
        printf 'previous_slot=%s\n' "$boot_slot"
        ;;
    health)
        [ "$(uname -r)" = "$abi" ]
        grep -Fxq 'N: Name="cros_ec"' /proc/bus/input/devices ||
            { echo 'Magneton built-in keyboard did not register' >&2; exit 1; }
        grep -q 'sof-mt8186_rt10' /proc/asound/cards
        grep -q '^00-.*playback' /proc/asound/pcm
        grep -q '^00-.*capture' /proc/asound/pcm
        for policy in policy0 policy6; do
            grep -qx mtk-cpufreq "/sys/devices/system/cpu/cpufreq/$policy/scaling_driver"
        done
        test -L /sys/bus/platform/drivers/mtk-svs/1100bc00.svs
        grep -qx up /sys/class/net/wlan0/operstate
        test "$(basename "$(readlink /sys/class/net/wlan0/device/driver)")" = mt7921s
        for module in ite_it6505 snd_soc_mtk_common mtk_svs; do
            test -d "/sys/module/$module"
        done
        grep -q 'Name="Synaptics TM3553-003"' /proc/bus/input/devices
        grep -qx connected /sys/class/drm/card*-eDP-*/status
        test -c /dev/dri/renderD128
        timeout 10 eglinfo -B 2>/dev/null | grep -q 'Mali-G52.*Panfrost'
        test -d /sys/class/bluetooth/hci0
        test -d /sys/class/tpm/tpm0
        grep -qx Battery /sys/class/power_supply/*/type
        [ "$(findmnt -n -o FSTYPE /)" = ext4 ]

        camera=
        for name in /sys/class/video4linux/video*/name; do
            grep -q 'Integrated RGB Camera' "$name" || continue
            device="/dev/$(basename "$(dirname "$name")")"
            if v4l2-ctl -d "$device" --list-formats | grep -q "'MJPG'"; then
                camera=$device
                break
            fi
        done
        [ -n "$camera" ]
        timeout 12 v4l2-ctl -d "$camera" --set-fmt-video=width=640,height=480,pixelformat=MJPG \
            --stream-mmap=4 --stream-count=20 --stream-to=/dev/null
        echo 'Input, audio PCM, CPU, SVS, WLAN, Bluetooth controller, display, Panfrost, webcam, TPM, battery and ext4 checks passed'
        dkms status -k "$abi"
        depthchargectl list
        printf 'boot_slot=%s\n' "$boot_slot"
        ;;
    arm-rollback)
        previous_slot=$3
        [ ! -e "$dropin" ] && [ "$previous_slot" != "$boot_slot" ]
        depthchargectl list | awk -v previous="$previous_slot" '
            $4 == previous && $1 == 1 && $2 > 0 { found = 1 }
            END { exit !found }'
        install -d "$(dirname "$dropin")"
        printf '[Unit]\nConditionKernelCommandLine=!kern_guid=%s\n' "$boot_guid" >"$dropin"
        systemctl daemon-reload
        depthchargectl bless --oneshot "$boot_slot"
        depthchargectl list
        ;;
    slot)
        depthchargectl list
        printf 'boot_slot=%s\n' "$boot_slot"
        ;;
    clear-rollback)
        rm -f "$dropin"
        systemctl daemon-reload
        ;;
    recover)
        previous_slot=$3
        depthchargectl list | awk -v previous="$previous_slot" '
            $4 == previous && $1 == 1 && $2 > 0 { found = 1 }
            END { exit !found }'
        depthchargectl bless "$previous_slot"
        ;;
    *) exit 2 ;;
esac
