//! Diskless menu smoke and diagnostic-log readback on virtual USB storage.

use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use serde::Serialize;

use crate::emulate::{contains, qemu};
use crate::error::{Error, IoContext, Result, ensure};
use crate::fsutil::{read, read_text, sha256_file, write};
use crate::policy::{IMAGE_NAME, Variant};
use crate::process::Cmd;
use crate::{gpt, kernel};

#[derive(Serialize)]
struct Report {
    image_sha256: String,
    variant: String,
    expected_timeout: bool,
    installer_menu: bool,
    diagnostic_uptime_seconds: Option<f64>,
    physical_boot: &'static str,
    physical_wifi: &'static str,
}

/// No target disk or network. Diagnostic mode attaches only a newly copied
/// regular-file medium, and requires a fresh FAT volume to avoid stale logs.
pub fn run(media: &Path, test_dir: &Path) -> Result<()> {
    let image = media.join(IMAGE_NAME);
    ensure(fs::metadata(&image).at(&image)?.is_file(), || {
        "expected a regular installer image".into()
    })?;
    ensure(!test_dir.exists(), || {
        "preserve previous smoke results; choose a new directory".into()
    })?;
    let signed =
        kernel::signed_cmdline(&read_text(&media.join("reports/kernel-verification.txt"))?)?;
    let variant = Variant::from_cmdline(&signed)
        .ok_or_else(|| Error::invalid("unknown signed installer variant"))?;
    let image_sha256 = sha256_file(&image)?;
    if let Some(parent) = test_dir.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    fs::DirBuilder::new()
        .mode(0o700)
        .create(test_dir)
        .at(test_dir)?;
    let diagnostic = variant == Variant::Diagnostic;
    let mut command = qemu(if diagnostic { "180" } else { "90" });
    let mut fat = None;
    let guid = if diagnostic {
        let medium = test_dir.join("medium.img");
        Cmd::new("cp")
            .args(["--reflink=auto", "--sparse=always"])
            .arg(&image)
            .arg(&medium)
            .run()?;
        let parts = gpt::read(&medium)?;
        ensure(parts.len() == 3, || {
            "diagnostic media needs three partitions".into()
        })?;
        let offset = parts[2]
            .first
            .checked_mul(512)
            .ok_or_else(|| Error::invalid("FAT byte offset overflow"))?;
        let source = format!("{}@@{offset}", medium.display());
        let listing = Cmd::new("mdir")
            .args(["-b", "-i"])
            .arg(&source)
            .arg("::/")
            .text()?;
        ensure(listing.trim().is_empty(), || {
            "diagnostic FAT volume is not fresh; refusing stale log evidence".into()
        })?;
        command = command
            .args(["-device", "qemu-xhci", "-drive"])
            .arg(format!(
                "if=none,id=medium,format=raw,file={}",
                medium.display()
            ))
            .args(["-device", "usb-storage,drive=medium"]);
        fat = Some(source);
        Some(parts[0].partuuid())
    } else {
        None
    };
    let append = command_line(variant, guid.as_deref())?;
    command
        .arg("-kernel")
        .arg(media.join("reports/linux"))
        .arg("-initrd")
        .arg(media.join("reports/installer-initrd.xz"))
        .arg("-append")
        .arg(&append)
        .args(["-nic", "none"])
        .expect_exit(124)
        .stdout_to(&test_dir.join("console.log"))?;
    check_menu(&read(&test_dir.join("console.log"))?)?;
    let diagnostic_uptime_seconds = if let Some(fat) = fat {
        for name in ["uptime.txt", "dmesg.txt", "modules.txt"] {
            Cmd::new("mcopy")
                .arg("-i")
                .arg(&fat)
                .arg(format!("::/boot-1/{name}"))
                .arg(test_dir.join(name))
                .run()?;
            ensure(!read(&test_dir.join(name))?.is_empty(), || {
                format!("empty diagnostic {name}")
            })?;
        }
        ensure(
            contains(&read(&test_dir.join("dmesg.txt"))?, b"Linux version "),
            || "diagnostic kernel log missing Linux version".into(),
        )?;
        Some(check_uptime(&read_text(&test_dir.join("uptime.txt"))?)?)
    } else {
        None
    };
    ensure(sha256_file(&image)? == image_sha256, || {
        "original installer image changed".into()
    })?;
    write(
        &test_dir.join("result.json"),
        crate::repo::to_json(&Report {
            image_sha256,
            variant: variant.label().into(),
            expected_timeout: true,
            installer_menu: true,
            diagnostic_uptime_seconds,
            physical_boot: "NOT RUN: generic QEMU virt only",
            physical_wifi: "NOT RUN: no network attached",
        })?,
    )
}

fn command_line(variant: Variant, guid: Option<&str>) -> Result<String> {
    ensure((variant == Variant::Diagnostic) == guid.is_some(), || {
        "diagnostic smoke requires its copied medium GUID".into()
    })?;
    let signed = match guid {
        Some(guid) => variant
            .cmdline()
            .replace("kern_guid=%U", &format!("kern_guid={guid}")),
        None => variant.cmdline().replace("kern_guid=%U ", ""),
    };
    let (before, after) = signed
        .split_once(" --- ")
        .ok_or_else(|| Error::invalid("installer command line lacks separator"))?;
    Ok(format!("{before} console=ttyAMA0 priority=low --- {after}"))
}

fn check_menu(console: &[u8]) -> Result<()> {
    ensure(
        contains(console, b"Debian installer main menu") && contains(console, b"Choose language"),
        || "d-i menu/language prompt not observed in console.log".into(),
    )
}

fn check_uptime(text: &str) -> Result<f64> {
    let value: f64 = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .parse()
        .map_err(|_| Error::invalid("invalid diagnostic uptime"))?;
    ensure(value.is_finite() && value >= 30.0, || {
        "diagnostic log is stale, incomplete or has invalid uptime".into()
    })?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_keeps_audio_protection_and_uses_only_the_copied_medium() -> Result<()> {
        let standard = command_line(Variant::Standard, None)?;
        assert!(!standard.contains("kern_guid") && !standard.contains("tillyos.log"));
        for line in [
            standard,
            command_line(Variant::Diagnostic, Some("TEST-GUID"))?,
        ] {
            assert!(line.contains("module_blacklist=snd,snd_sof_mt8186"));
            assert!(
                line.contains("console=tty0") && line.contains("console=ttyAMA0 priority=low ---")
            );
        }
        assert!(command_line(Variant::Diagnostic, None).is_err());
        assert!(command_line(Variant::Standard, Some("TEST-GUID")).is_err());
        Ok(())
    }

    #[test]
    fn menu_and_fresh_log_evidence_cannot_be_missing() -> Result<()> {
        check_menu(b"Debian installer main menu\nChoose language")?;
        assert!(check_menu(b"Linux started").is_err());
        assert!(check_menu(b"Debian installer main menu").is_err());
        assert_eq!(check_uptime("174.84 282.64\n")?, 174.84);
        for bad in ["", "NaN", "inf", "-1", "1.2", "bad"] {
            assert!(check_uptime(bad).is_err());
        }
        Ok(())
    }
}
