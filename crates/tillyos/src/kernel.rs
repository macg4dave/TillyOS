//! Inspection of a signed ChromeOS kernel partition image (regular file).

use std::path::Path;

use crate::board;
use crate::error::{Error, Result, ensure};
use crate::fdt::Fdt;
use crate::fsutil::{TempDir, read, write};
use crate::process::Cmd;

const DEVKEYS: &str = "/usr/share/vboot/devkeys/";

pub struct KernelReport {
    /// Signed kernel command line.
    pub cmdline: String,
    /// The FIT payload.
    pub fit: Fdt,
    pub magneton_dtbs: Vec<String>,
}

/// Verify the developer-key signature, require an ARM64 FIT with all three
/// Magneton DTBs, and write `kernel-verification.txt` and `fit-description.txt`.
pub fn inspect(packed: &Path, reports: &Path) -> Result<KernelReport> {
    std::fs::create_dir_all(reports).map_err(|source| Error::Io {
        path: reports.to_path_buf(),
        source,
    })?;
    let verification = Cmd::new("vbutil_kernel")
        .arg("--verify")
        .arg(packed)
        .args([
            "--signpubkey",
            &format!("{DEVKEYS}kernel_subkey.vbpubk"),
            "--verbose",
        ])
        .text()?;
    write(&reports.join("kernel-verification.txt"), &verification)?;
    let cmdline = signed_cmdline(&verification)?;

    let work = TempDir::new("tillyos-kernel-")?;
    let itb = work.path().join("kernel.itb");
    Cmd::new("vbutil_kernel")
        .arg("--get-vmlinuz")
        .arg(packed)
        .arg("--vmlinuz-out")
        .arg(&itb)
        .run()?;
    Cmd::new("dumpimage")
        .arg("-l")
        .arg(&itb)
        .stdout_to(&reports.join("fit-description.txt"))?;
    let fit = Fdt::parse(&read(&itb)?)?;
    ensure(
        fit.require("/images/kernel-1")?.prop_str("arch") == Some("arm64"),
        || "FIT kernel is not arm64".into(),
    )?;
    let magneton_dtbs = magneton_dtbs(&fit)?;
    ensure(magneton_dtbs.len() == 3, || {
        format!("expected 3 Magneton DTBs, found {}", magneton_dtbs.len())
    })?;
    Ok(KernelReport {
        cmdline,
        fit,
        magneton_dtbs,
    })
}

/// Embedded Magneton DTB descriptions, each checked by its root compatible.
fn magneton_dtbs(fit: &Fdt) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for image in &fit.require("/images")?.children {
        let Some(description) = image.prop_str("description") else {
            continue;
        };
        if !(image.name.starts_with("fdt-") && description.starts_with("mt8186-corsola-magneton-"))
        {
            continue;
        }
        let data = image
            .prop("data")
            .ok_or_else(|| Error::invalid(format!("{description}: DTB data missing")))?;
        let dtb = Fdt::parse(data)?;
        ensure(
            board::is_magneton(dtb.root.prop_strings("compatible")),
            || format!("{description} does not declare a Magneton compatible"),
        )?;
        found.push(description.to_owned());
    }
    Ok(found)
}

/// The command line printed after `Config:` by `vbutil_kernel --verify --verbose`.
pub fn signed_cmdline(verification: &str) -> Result<String> {
    let mut lines = verification.lines();
    lines
        .by_ref()
        .find(|line| line.trim() == "Config:")
        .ok_or_else(|| Error::invalid("signed kernel has no command line"))?;
    let cmdline = lines.next().unwrap_or_default().trim();
    ensure(!cmdline.is_empty(), || {
        "signed kernel command line is empty".into()
    })?;
    Ok(cmdline.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmdline_is_taken_from_verbose_verification() -> Result<()> {
        // Format of vboot-kernel-utils in Debian trixie.
        let text = "Preamble:\n  Size:  0xfb48\nBody verification succeeded.\nConfig:\n\
                    console=tty0 kern_guid=%U --- quiet\n";
        assert_eq!(signed_cmdline(text)?, "console=tty0 kern_guid=%U --- quiet");
        assert!(signed_cmdline("no config here").is_err());
        assert!(signed_cmdline("Config:\n\n").is_err());
        Ok(())
    }
}
