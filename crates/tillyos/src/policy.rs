//! Boot policy shared by media construction and validation.

/// Installer media file name.
pub const IMAGE_NAME: &str = "tillyos-magneton-debian13-installer-arm64.img";

/// Debian d-i 20250803 release date; fixed timestamps keep builds reproducible.
pub const SOURCE_DATE_EPOCH: u64 = 1_754_179_200;

/// Signed installer kernel command line.
///
/// - `console=tty0`: Magneton's DTB sets `stdout-path = "serial0:115200n8"`.
///   Without an explicit console Linux makes that UART the system console and
///   d-i runs on it, leaving the internal display with only a cursor (seen on
///   the physical Chromebook, 2026-12-02). depthcharge-tools copies this
///   command line into the installed system, so it also fixes the target.
/// - `kern_guid=%U`: Depthcharge substitutes the booted partition's PARTUUID.
/// - Audio stays blocked until speaker safety has been tested.
pub const SIGNED_CMDLINE: &str = "console=tty0 kern_guid=%U --- quiet \
module_blacklist=snd,snd_sof_mt8186 modprobe.blacklist=snd,snd_sof_mt8186";

/// Diagnostic variant: every kernel message is printed over the installer
/// screen, and `tillyos.log` starts the overlay's log writer, which copies
/// installer and kernel state to the medium's FAT partition (`LOG_LABEL`).
pub const DIAGNOSTIC_CMDLINE: &str = "console=tty0 kern_guid=%U tillyos.log --- loglevel=7 \
ignore_loglevel module_blacklist=snd,snd_sof_mt8186 modprobe.blacklist=snd,snd_sof_mt8186";

/// FAT volume label of the diagnostic log partition (read by Windows and by
/// the overlay's diagnostic-log.sh).
pub const LOG_LABEL: &str = "TILLYOSLOG";

/// Which signed command line the media carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Standard,
    Diagnostic,
}

impl Variant {
    pub fn cmdline(self) -> &'static str {
        match self {
            Variant::Standard => SIGNED_CMDLINE,
            Variant::Diagnostic => DIAGNOSTIC_CMDLINE,
        }
    }

    /// The variant whose signed command line is exactly `cmdline`.
    pub fn from_cmdline(cmdline: &str) -> Option<Variant> {
        [Variant::Standard, Variant::Diagnostic]
            .into_iter()
            .find(|v| v.cmdline() == cmdline.trim())
    }

    pub fn label(self) -> &'static str {
        match self {
            Variant::Standard => "standard",
            Variant::Diagnostic => "DIAGNOSTIC (verbose kernel log, TILLYOSLOG log partition)",
        }
    }
}

/// Parameters the validator requires in the signed installer command line.
pub const REQUIRED_INSTALLER_PARAMS: [&str; 4] = [
    "console=tty0",
    "kern_guid=%U",
    "module_blacklist=snd,snd_sof_mt8186",
    "modprobe.blacklist=snd,snd_sof_mt8186",
];

/// Parameters the installed system's signed kernel must carry.
pub const REQUIRED_TARGET_PARAMS: [&str; 1] = ["console=tty0"];

/// Debian kernel ABI the pinned installer ships.
pub const KERNEL_ABI: &str = "6.12.117+deb13-arm64";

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
        for variant in [Variant::Standard, Variant::Diagnostic] {
            let cmdline = variant.cmdline();
            assert!(missing_params(cmdline, &REQUIRED_INSTALLER_PARAMS).is_empty());
            assert!(missing_params(cmdline, &REQUIRED_TARGET_PARAMS).is_empty());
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
        assert_eq!(Variant::from_cmdline("kern_guid=%U --- quiet"), None);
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
            missing_params("xconsole=tty0", &REQUIRED_TARGET_PARAMS),
            ["console=tty0"]
        );
    }
}
