//! Boot policy shared by media construction and validation.

/// Installer media file name. The media carry a package archive, so an
/// installation needs no network; "DVD" is only the name: it is a disk image
/// for a USB stick or SD card.
pub const IMAGE_NAME: &str = "tillyos-magneton-debian13-dvd-installer-arm64.img";

/// Decimal download budget for a single release asset, including update headroom.
pub fn check_download_size(bytes: u64) -> crate::error::Result<()> {
    const LIMIT: u64 = 1_900_000_000;
    crate::error::ensure(bytes <= LIMIT, || {
        format!("compressed installer is {bytes} bytes, exceeding the {LIMIT} byte budget")
    })
}

/// Largest DVD image: a "16 GB" USB stick holds at least 15 × 10⁹ bytes
/// (manufacturers count decimal gigabytes and reserve some for wear levelling).
pub const DVD_MAX_BYTES: u64 = 15_000_000_000;

/// ISO 9660 volume ID of the DVD package partition (at most 32 characters).
pub const DVD_VOLUME_ID: &str = "TILLYOS_13_ARM64";

/// What an installation can install, besides every package of Priority
/// required, important or standard (debootstrap's base and tasksel's standard
/// task) without a network: GNOME, Xfce (pre-pkgsel.d/10tillyos-apps.sh offers
/// KDE Plasma and the app collections from the network), the SSH server and client, the TillyOS
/// hooks' packages and what d-i's
/// own components install for common answers (encryption, LVM, file systems).
/// `firmware-mediatek` is not listed: the pinned backports package goes on the
/// medium instead. Only their dependencies go on the medium, not their
/// recommendations (other languages, server software), except for the
/// desktops: each offered desktop goes on the medium with every
/// recommendation an online installation installs (dvd::pin).
pub const DVD_PACKAGES: [&str; 43] = [
    "task-desktop",
    "task-gnome-desktop",
    "task-xfce-desktop",
    "task-laptop",
    "task-english",
    // tasksel adds it for en_GB: British spelling, hyphenation and Firefox.
    "task-british-desktop",
    "task-ssh-server",
    "openssh-server",
    "openssh-client",
    "pipewire-audio",
    "alsa-ucm-conf",
    "linux-image-arm64",
    "linux-headers-arm64",
    "dkms",
    "depthcharge-tools",
    "initramfs-tools",
    // d-i can request this for initramfs compression during offline installs.
    "zstd",
    "locales",
    "console-setup",
    "keyboard-configuration",
    "sudo",
    "cryptsetup",
    "cryptsetup-initramfs",
    "lvm2",
    "btrfs-progs",
    "xfsprogs",
    "dosfstools",
    "e2fsprogs",
    "tasksel",
    "popularity-contest",
    "unattended-upgrades",
    "installation-report",
    "network-manager",
    "wpasupplicant",
    "iw",
    "wireless-regdb",
    "ca-certificates",
    // The pre-pkgsel hook installs it on every installation, for Visual
    // Studio Code's repository key.
    "gpg",
    "laptop-detect",
    // base-installer installs it when hw-detect finds a USB bus.
    "usbutils",
    "eatmydata",
    "apt-transport-https",
    "systemd-timesyncd",
];

/// App collections whose applications go on the medium with every
/// recommendation: the command-line groups of the Recommended profile. The
/// pre-pkgsel hook selects them for every installation without a network.
pub const OFFLINE_COLLECTIONS: [&str; 3] = ["tools", "files", "monitor"];

/// Debian d-i 20250803 release date; fixed timestamps keep builds reproducible.
pub const SOURCE_DATE_EPOCH: u64 = 1_754_179_200;

/// Signed installer kernel command line.
///
/// - `console=tty0`: Magneton's DTB sets `stdout-path = "serial0:115200n8"`.
///   Without an explicit console Linux makes that UART the system console and
///   d-i runs on it, leaving the internal display with only a cursor (seen on
///   the physical Chromebook, 2026-12-02). The target has its own command line.
/// - `kern_guid=%U`: Depthcharge substitutes the booted partition's PARTUUID.
///   It comes first because Debian's `mkdepthcharge` always prepends it.
/// - No module is blocked: Magneton audio problems are fixed, not hidden.
pub const SIGNED_CMDLINE: &str = "kern_guid=%U console=tty0 dpms=false consoleblank=0 --- quiet";

/// Diagnostic variant: every kernel message is printed over the installer
/// screen, and `tillyos.log` starts the overlay's log writer, which copies
/// installer and kernel state to the medium's FAT partition (`LOG_LABEL`).
pub const DIAGNOSTIC_CMDLINE: &str = "kern_guid=%U console=tty0 dpms=false consoleblank=0 tillyos.log --- loglevel=7 ignore_loglevel";

/// Text-only variant: the same graphical medium, but `DEBIAN_FRONTEND=newt`
/// (before `---`, so it reaches the installer environment and not the
/// installed system) makes d-i skip X and use the newt text frontend. It is
/// the manual fallback when the graphical frontend does not work on a device.
pub const TEXT_CMDLINE: &str =
    "kern_guid=%U console=tty0 dpms=false consoleblank=0 DEBIAN_FRONTEND=newt --- quiet";

/// FAT volume label of the diagnostic log partition (read by Windows and by
/// the diagnostic volume hook).
pub const LOG_LABEL: &str = "TILLYOSLOG";
pub const LOG_WRITER: &str = "usr/lib/tillyos/tillyos-diagnostic-log";

/// Which signed command line the media carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Standard,
    Diagnostic,
    Text,
    DebugVol,
    TextDebugVol,
}

impl Variant {
    pub fn has_log_volume(self) -> bool {
        matches!(self, Self::Diagnostic | Self::DebugVol | Self::TextDebugVol)
    }

    pub fn cmdline(self) -> &'static str {
        match self {
            Variant::Standard => SIGNED_CMDLINE,
            Variant::Diagnostic => DIAGNOSTIC_CMDLINE,
            Variant::Text => TEXT_CMDLINE,
            Variant::DebugVol => {
                "kern_guid=%U console=tty0 dpms=false consoleblank=0 tillyos.log --- quiet"
            }
            Variant::TextDebugVol => {
                "kern_guid=%U console=tty0 dpms=false consoleblank=0 DEBIAN_FRONTEND=newt tillyos.log --- quiet"
            }
        }
    }

    /// The variant whose signed command line is exactly `cmdline`.
    pub fn from_cmdline(cmdline: &str) -> Option<Variant> {
        [
            Self::Standard,
            Self::Diagnostic,
            Self::Text,
            Self::DebugVol,
            Self::TextDebugVol,
        ]
        .into_iter()
        .find(|v| v.cmdline() == cmdline.trim())
    }

    pub fn label(self) -> &'static str {
        match self {
            Variant::Standard => "standard",
            Variant::Diagnostic => "DIAGNOSTIC (verbose kernel log, TILLYOSLOG log partition)",
            Variant::Text => "text installer",
            Variant::DebugVol => "graphical installer with TILLYOSLOG log partition",
            Variant::TextDebugVol => "text installer with TILLYOSLOG log partition",
        }
    }
}

/// Parameters the validator requires in the signed installer command line.
pub const REQUIRED_INSTALLER_PARAMS: [&str; 2] = ["console=tty0", "kern_guid=%U"];

/// Installer-only diagnostic options, matched by parameter name.
#[cfg(any(unix, test))]
pub(crate) fn has_installer_diagnostics(cmdline: &str) -> bool {
    cmdline.split_whitespace().any(|word| {
        let name = word.split_once('=').map_or(word, |(name, _)| name);
        matches!(name, "tillyos.log" | "ignore_loglevel" | "loglevel")
    })
}

/// Debian kernel installer packages (udebs) built into the initrd, without
/// the `-<abi>-di` suffix: the netboot initrd's own set plus every module udeb
/// d-i otherwise downloads during an installation, because the archive's
/// default suite has no modules for the backports kernel (an installation then
/// never needs kernel modules from the network). `speakup-modules` (the
/// console screen reader) comes from Debian's graphical initrd.
/// `sound-modules`, also in that initrd, is deliberately left out: its stock
/// MT8186 drivers produce no Magneton audio without the DKMS fixes, and d-i's
/// alsa-utils startup raises mixer levels next to the unprotected RT1019P
/// amplifier. Installer audio needs the fixed drivers and an attended test.
/// `tillyos installer pin-kernel` adds dependencies.
pub const KERNEL_UDEBS: [&str; 27] = [
    "linux-binary",
    "ata-modules",
    "btrfs-modules",
    "cdrom-core-modules",
    "crypto-modules",
    "ext4-modules",
    "fat-modules",
    "fb-modules",
    "input-modules",
    "isofs-modules",
    "jfs-modules",
    "loop-modules",
    "md-modules",
    "mmc-modules",
    "nic-modules",
    "nic-shared-modules",
    "nic-usb-modules",
    "nic-wireless-modules",
    "sata-modules",
    "scsi-core-modules",
    "scsi-modules",
    "speakup-modules",
    "uinput-modules",
    "usb-modules",
    "usb-serial-modules",
    "usb-storage-modules",
    "xfs-modules",
];

/// Debian's full module package for the pinned kernel (`<name>-<abi>`).
pub const KERNEL_MODULES_PACKAGE: &str = "linux-modules";

/// Modules (relative to `usr/lib/modules/<abi>/`) that Magneton needs in the
/// installer but that no Debian kernel udeb ships, copied unchanged from
/// `KERNEL_MODULES_PACKAGE`.
///
/// - `reset-gpio`: with the 7.3 kernel (not the earlier 6.12 baseline)
///   `pwrseq_simple` obtains the Wi-Fi `wifi-pwrseq` node's `reset-gpios`
///   through the reset framework, which binds them with this driver
///   (`auxiliary:reset.gpio`). Without it the
///   power sequence defers forever, the SDIO host never probes and d-i finds
///   no network card (Magneton diagnostic log, 2026-12-02). Debian builds it
///   as a module (`CONFIG_RESET_GPIO=m`) but no udeb in trixie-backports
///   7.3.4 or unstable 7.3.6 contains it.
/// - `mediatek-cpufreq` and `mtk-cci-devfreq`: MT8186 CPU and CCI frequency
///   scaling, loaded by debian-installer-startup.d/S35tillyos-cpufreq.
///   Without them the installer ran at the firmware's boot clock, with SDIO
///   Wi-Fi at about 80 KB/s (Magneton, 2026-12-05). Neither has module
///   dependencies; the PMIC regulators they use are already in the
///   installer.
/// - LVTS supplies the CPU temperature readings needed for thermal throttling.
pub const EXTRA_INSTALLER_MODULES: [&str; 4] = [
    "kernel/drivers/thermal/mediatek/lvts_thermal.ko.xz",
    "kernel/drivers/reset/reset-gpio.ko.xz",
    "kernel/drivers/cpufreq/mediatek-cpufreq.ko.xz",
    "kernel/drivers/devfreq/mtk-cci-devfreq.ko.xz",
];

/// The signed command line without the `kern_guid=%U` that mkdepthcharge
/// prepends itself.
pub fn mkdepthcharge_cmdline(signed: &str) -> Option<&str> {
    signed.strip_prefix("kern_guid=%U ")
}

/// Missing required parameters in a command line.
pub fn missing_params<'a>(cmdline: &str, required: &[&'a str]) -> Vec<&'a str> {
    let words: Vec<&str> = cmdline.split_whitespace().collect();
    required
        .iter()
        .copied()
        .filter(|p| !words.contains(p))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_cmdline_has_every_required_parameter() {
        for variant in [Variant::Standard, Variant::Diagnostic, Variant::Text] {
            let cmdline = variant.cmdline();
            assert!(missing_params(cmdline, &REQUIRED_INSTALLER_PARAMS).is_empty());
        }
        let diagnostic: Vec<_> = DIAGNOSTIC_CMDLINE.split_whitespace().collect();
        assert!(!diagnostic.contains(&"quiet") && diagnostic.contains(&"loglevel=7"));
        assert!(diagnostic.contains(&"tillyos.log"));
        assert!(
            !SIGNED_CMDLINE
                .split_whitespace()
                .any(|w| w == "tillyos.log")
        );
        assert_eq!(
            Variant::from_cmdline(SIGNED_CMDLINE),
            Some(Variant::Standard)
        );
        assert_eq!(
            Variant::from_cmdline(DIAGNOSTIC_CMDLINE),
            Some(Variant::Diagnostic)
        );
        assert_eq!(Variant::from_cmdline(TEXT_CMDLINE), Some(Variant::Text));
        assert_eq!(Variant::from_cmdline("kern_guid=%U --- quiet"), None);
    }

    #[test]
    fn text_variant_sets_the_frontend_only_for_the_installer() {
        let (installer, target) = TEXT_CMDLINE.split_once(" --- ").unwrap_or_default();
        assert!(
            installer
                .split_whitespace()
                .any(|w| w == "DEBIAN_FRONTEND=newt")
        );
        assert!(!target.contains("DEBIAN_FRONTEND"));
        assert!(!SIGNED_CMDLINE.contains("DEBIAN_FRONTEND"));
        assert!(!has_installer_diagnostics(TEXT_CMDLINE));
    }

    #[test]
    fn diagnostic_parameters_are_identified_by_name() {
        assert!(has_installer_diagnostics(DIAGNOSTIC_CMDLINE));
        assert!(!has_installer_diagnostics(SIGNED_CMDLINE));
        for cmdline in ["tillyos.log=1", "ignore_loglevel=1", "loglevel=7"] {
            assert!(has_installer_diagnostics(cmdline));
        }
        assert!(!has_installer_diagnostics("other=tillyos.log"));
    }

    #[test]
    fn installer_carries_no_audio_drivers_until_tested() {
        assert!(!KERNEL_UDEBS.contains(&"sound-modules"));
    }

    #[test]
    fn signed_command_lines_block_no_modules() {
        for cmdline in [SIGNED_CMDLINE, DIAGNOSTIC_CMDLINE, TEXT_CMDLINE] {
            assert!(!cmdline.contains("blacklist"), "{cmdline}");
        }
    }

    #[test]
    fn previous_cmdline_without_console_is_rejected() {
        // The command line of the image that showed only a cursor on Magneton.
        let previous = "kern_guid=%U --- quiet module_blacklist=snd,snd_sof_mt8186 \
                        modprobe.blacklist=snd,snd_sof_mt8186";
        assert_eq!(
            missing_params(previous, &REQUIRED_INSTALLER_PARAMS),
            ["console=tty0"]
        );
        // Whole-word match only.
        assert_eq!(
            missing_params("xconsole=tty0", &["console=tty0"]),
            ["console=tty0"]
        );
    }
}
