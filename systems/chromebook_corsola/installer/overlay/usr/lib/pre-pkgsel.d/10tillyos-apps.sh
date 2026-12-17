#!/bin/sh
# debconf's db_go takes no arguments; shellcheck reads its "$@" as unused.
# shellcheck disable=SC2119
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
    # The wireless driver can reset power saving when it associates.
    for radio in /sys/class/net/*/phy80211; do
        [ -e "$radio" ] || continue
        interface=${radio%/*}
        /usr/lib/tillyos/iw dev "${interface##*/}" set power_save off ||
            logger -t tillyos "Could not disable Wi-Fi power saving"
    done
    # shellcheck source=systems/chromebook_corsola/installer/overlay/usr/lib/tillyos/debian-sources.sh
    . /usr/lib/tillyos/debian-sources.sh
    online=true
    if [ -e "$debian_sources" ] &&
       ! log-output -t tillyos in-target apt-get \
           -o Dir::Etc::sourcelist=sources.list.d/debian.sources \
           -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false \
           -o Acquire::Retries=1 -o Acquire::https::Timeout=20 \
           -o APT::Update::Error-Mode=any update; then
        online=false
        # A retry may see our previous file. The finish hook can recreate
        # only the defaults, never a custom preseeded archive.
        if [ "$(cat "$debian_sources")" = "$(default_debian_sources)" ]; then
            rm -f "$debian_sources"
        fi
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
# The installer offers GNOME, Xfce, the SSH server and ShellMate, all on the
# medium, and with a network KDE Plasma and the TillyOS collections. Keep the
# tasks tasksel selects by itself (standard utilities with the SSH client,
# laptop and language support); drop every other task.
# - The common desktop task is installed without a checkbox, like standard:
#   every desktop needs it, and the language tasks that enhance it
#   (Enhances: desktop) install only when it is selected. Its desktops lose
#   Parent, which tasksel shows as a "..." prefix under it.
# - GNOME and Xfce are both selected; KDE Plasma is offered unselected.
# - TillyOS selects the SSH server (Debian marks it only on servers) and
#   ShellMate; either can be unselected.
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
        'Parent: desktop') continue ;;
        'Test-new-install: '*) [ "$task" != standard ] || line='Test-new-install: install skip' ;;
        'Test-desktop: '*) [ "$task" != desktop ] || line='Test-new-install: install skip' ;;
        'Test-default-desktop: '*)
            case "$task" in
                gnome-desktop|xfce-desktop) line='Test-new-install: mark show' ;;
            esac
            ;;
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
# ShellMate is a TillyOS package on the medium; 08tillyos-shellmate.sh
# updates it from the TillyOS archive when it was selected here.
cat >>"$filtered" <<'EOF'
Task: shellmate
Relevance: 9
Description: ShellMate helpers for the Bash terminal
 System summaries, archive extraction and other helpers for interactive Bash.
Key:
  shellmate
Section: user
Test-new-install: mark show

EOF
# The installer's BusyBox grep has no whole-line or context options.
awk -v online="$online" '
    /^Task: / { task = $2; seen[task] = 1 }
    /^Parent: / { parent = 1 }
    $0 == "Test-new-install: mark show" { marked[task] = 1 }
    $0 == "Test-new-install: install skip" { hidden[task] = 1 }
    END {
        exit !(hidden["desktop"] && hidden["standard"] && !parent &&
               marked["gnome-desktop"] && marked["xfce-desktop"] &&
               marked["ssh-server"] && marked["shellmate"] &&
               (online != "true" || seen["kde-desktop"]))
    }
' "$filtered"
# pkgsel continues to tasksel even if a hook fails. Publish the verified
# desktop choices before any optional application questions can fail.
mv "$filtered" "$tasks"

# Hold back recommendations the desktops do without, and take every package
# the medium has from it, while tasksel runs. 03tillyos-online-apps.sh
# removes both and completes the chosen collections.
preferences=/target/etc/apt/preferences.d
mkdir -p "$preferences"
cp /usr/share/tillyos/installer/held-back.pref "$preferences/tillyos-installer-held-back.pref"
medium_pin=$preferences/tillyos-installer-prefer-medium.pref
cp /usr/share/tillyos/installer/prefer-medium.pref "$medium_pin"

# With the medium preferred, a package only Debian's archive has (KDE Plasma)
# could need a newer version of one the medium has. APT would then refuse
# it, or silently skip it as a recommendation. So resolve every offered
# task's key packages together, as tasksel would, with and without the
# preference. Keep it only if both install the same packages; otherwise the
# desktop takes Debian's updates, as without it.
planned_packages() {
    # shellcheck disable=SC2086 # one argument per package
    in-target --pass-stdout apt-get -s -q -o APT::Install-Recommends=true install $keys \
        >"$1.simulated" || return 1
    awk '$1 == "Inst" { print $2 }' "$1.simulated" >"$1"
}
medium_pin_is_safe() {
    plan=/tmp/tillyos-medium-plan
    in-target --pass-stdout apt-cache pkgnames >"$plan.names" || return 1
    locale=
    if db_get debian-installer/locale; then locale=$RET; fi
    # Every task except other languages': tasksel offers language tasks
    # (Test-lang) for the installer's language, and their desktop variants
    # when they enhance only tasks that are offered.
    keys=$(awk -v locale="${locale%%.*}" '
        FNR == NR { known[$0] = 1; next }
        function flush() {
            if (task != "") {
                n++; name[n] = task; l10n[n] = section == "l10n"
                lang[n] = testlang; enhances[n] = enh; packages[n] = keys
            }
            task = section = testlang = enh = keys = ""; key = 0
        }
        /^$/ { flush(); next }
        /^Task: / { task = $2 }
        /^Section: / { section = $2 }
        /^Test-lang: / { testlang = $2 }
        /^Enhances: / { enh = substr($0, 11) }
        /^Key:/ { key = 1; next }
        /^[^ ]/ { key = 0 }
        key && /^ / { keys = keys " " $1 }
        END {
            flush()
            split(locale, parts, "_")
            for (i = 1; i <= n; i++)
                if (!l10n[i] || (lang[i] != "" && (lang[i] == locale || lang[i] == parts[1])))
                    offered[name[i]] = 1
            for (i = 1; i <= n; i++) {
                if (!l10n[i] || lang[i] != "" || enhances[i] == "") continue
                ok = 1
                m = split(enhances[i], list, /, */)
                for (j = 1; j <= m; j++) if (!(list[j] in offered)) ok = 0
                if (ok) offered[name[i]] = 1
            }
            for (i = 1; i <= n; i++) {
                if (!(name[i] in offered)) continue
                m = split(packages[i], list, " ")
                for (j = 1; j <= m; j++)
                    if ((list[j] in known) && !seen[list[j]]++) print list[j]
            }
        }
    ' "$plan.names" "$tasks")
    if [ -z "$keys" ]; then
        logger -t tillyos "No offered task has a known key package"
        return 1
    fi
    if ! planned_packages "$plan.with"; then
        logger -t tillyos "APT cannot install the offered tasks with the medium's versions"
        return 1
    fi
    mv "$medium_pin" "$plan.pref"
    without=0
    planned_packages "$plan.without" || without=$?
    mv "$plan.pref" "$medium_pin"
    if [ "$without" -ne 0 ]; then
        # Debian's newer versions do not install together; the medium's do.
        logger -t tillyos "APT cannot install the offered tasks with Debian's versions; keeping the medium's"
        return 0
    fi
    # The same, nonempty set of packages either way.
    awk '
        FNR == NR { with[$0] = 1; n++; next }
        { m++; if (!($0 in with)) differ = 1 }
        END { exit !(n > 0 && n == m && !differ) }
    ' "$plan.with" "$plan.without" && return 0
    logger -t tillyos "The medium's versions would change which packages the offered tasks install"
    return 1
}
if [ "$online" = true ] && ! medium_pin_is_safe; then
    rm -f "$medium_pin"
    logger -t tillyos "The medium's versions do not suit every offered task: the desktop takes Debian's updates"
fi
rm -f /tmp/tillyos-medium-plan*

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
    # Recommended or Minimal. Software Centre offers every other application
    # after installation.
    if ask tillyos/profile && [ "$RET" = Recommended ]; then
        awk -F '\t' '{ print $1 }' "$catalogue/apps.map" >"$selection"
    fi
else
    # The command-line groups of the Recommended profile are on the medium
    # (dvd.rs, policy::OFFLINE_COLLECTIONS): without a network every
    # installation gets them.
    mkdir -p "${selection%/*}"
    printf '%s\n' tools files monitor >"$selection"
fi
