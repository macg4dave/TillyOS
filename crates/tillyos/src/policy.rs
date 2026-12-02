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
        assert!(missing_params(SIGNED_CMDLINE, &REQUIRED_INSTALLER_PARAMS).is_empty());
        assert!(missing_params(SIGNED_CMDLINE, &REQUIRED_TARGET_PARAMS).is_empty());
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
