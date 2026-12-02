//! Build TillyOS installer media from the pinned official Debian image using
//! regular files only: no mounts, loop devices, root or account preseeds.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::acquire;
use crate::error::{Error, IoContext, Result, ensure};
use crate::fdt::Fdt;
use crate::fetch::Fetch;
use crate::fsutil::{self, TempDir, sha256_file, write};
use crate::gpt;
use crate::kernel;
use crate::policy::{IMAGE_NAME, KERNEL_ABI, LOG_LABEL, SOURCE_DATE_EPOCH, Variant};
use crate::process::Cmd;
use crate::repo::{FirmwareLock, InstallerLock, Repo, to_json};
use crate::validate;

const KERNEL_FIRST: u64 = 2048;
const KERNEL_SECTORS: u64 = 524_288; // 256 MiB
const IMAGE_BYTES: u64 = 1280 * 1024 * 1024;
const LOG_SECTORS: u64 = 262_144; // 128 MiB
const DEVKEYS: &str = "/usr/share/vboot/devkeys/";

#[derive(Serialize)]
struct Source<'a> {
    commit: &'a str,
    dirty: bool,
    debian: &'a InstallerLock,
    firmware: &'a FirmwareLock,
    overlay_sha256: &'a BTreeMap<String, String>,
}

/// Build into `destination`, which must not exist. Published only after
/// validation passes; a failed build leaves no output directory.
pub fn build(
    repo: &Repo,
    destination: &Path,
    variant: Variant,
    fetch: &dyn Fetch,
) -> Result<validate::Summary> {
    ensure(!destination.exists(), || {
        format!(
            "{} already exists; preserve it or choose a new directory",
            destination.display()
        )
    })?;
    let (commit, dirty) = source_identity(&repo.root)?;
    let debian = repo.installer_lock()?;
    let upstream = acquire::installer(repo, fetch)?.join(acquire::INSTALLER_RAW);
    let firmware_lock = repo.firmware_lock()?;
    let archive = acquire::firmware(&repo.output().join("dependencies"), &firmware_lock, fetch)?;

    let work = TempDir::new("tillyos-installer-")?;
    let w = work.path();
    let upstream_parts = gpt::read(&upstream)?;
    ensure(upstream_parts.len() == 2, || {
        "official installer image must have kernel and data partitions".into()
    })?;
    let packed = w.join("upstream.kernel");
    fsutil::copy_sectors(
        &upstream,
        upstream_parts[0].first,
        upstream_parts[0].sectors(),
        &packed,
    )?;
    let itb = w.join("installer.itb");
    Cmd::new("vbutil_kernel")
        .arg("--get-vmlinuz")
        .arg(&packed)
        .arg("--vmlinuz-out")
        .arg(&itb)
        .run()?;
    let mut fit = Fdt::parse(&fsutil::read(&itb)?)?;
    let original_kernel = fit.require_prop("/images/kernel-1", "data")?.to_vec();
    let ramdisk = fit.require_prop("/images/ramdisk-1", "data")?.to_vec();

    let overlay = w.join("overlay");
    fsutil::copy_tree(&repo.overlay(), &overlay)?;
    let overlay_sha256 = file_hashes(&overlay)?;
    stage_firmware(&archive, &overlay, w)?;
    let initrd = append_overlay(&overlay, &ramdisk, w)?;

    fit.node_mut("/images/ramdisk-1")
        .ok_or_else(|| Error::invalid("FIT ramdisk node missing"))?
        .set_prop("data", initrd.clone());
    write(&itb, fit.to_bytes()?)?;
    Cmd::new("mkimage")
        .arg("-F")
        .arg(&itb)
        .env("SOURCE_DATE_EPOCH", SOURCE_DATE_EPOCH.to_string())
        .run()?;
    // The kernel and every DTB/configuration stay exactly as Debian built them.
    let rebuilt = Fdt::parse(&fsutil::read(&itb)?)?;
    ensure(
        rebuilt.require_prop("/images/kernel-1", "data")? == original_kernel,
        || "kernel changed while rebuilding the FIT".into(),
    )?;

    let candidate = sign(&itb, variant.cmdline(), w)?;
    let image = w.join(IMAGE_NAME);
    assemble(&upstream, &upstream_parts[1], &candidate, &image)?;
    if variant == Variant::Diagnostic {
        let data_end = KERNEL_FIRST + KERNEL_SECTORS + upstream_parts[1].sectors();
        add_log_partition(&image, data_end, w)?;
    }

    let reports = w.join("reports");
    kernel::inspect(&candidate, &reports)?;
    Cmd::new("cgpt")
        .arg("show")
        .arg(&image)
        .stdout_to(&reports.join("gpt.txt"))?;
    write(&reports.join("installer-initrd.xz"), &initrd)?;
    write(&reports.join("linux"), &original_kernel)?;
    Cmd::new("dpkg-query")
        .arg("-W")
        .stdout_to(&reports.join("host-packages.tsv"))?;
    Cmd::new("lsinitramfs")
        .arg(reports.join("installer-initrd.xz"))
        .stdout_to(&reports.join("initrd-files.txt"))?;
    let compressed = w.join(format!("{IMAGE_NAME}.zst"));
    Cmd::new("zstd")
        .args(["-q", "-T0", "-10"])
        .arg(&image)
        .arg("-o")
        .arg(&compressed)
        .run()?;
    let source = Source {
        commit: &commit,
        dirty,
        debian: &debian,
        firmware: &firmware_lock,
        overlay_sha256: &overlay_sha256,
    };
    write(&reports.join("source.json"), to_json(&source)?)?;
    write(
        &reports.join("build-report.txt"),
        format!(
            "TillyOS Debian Installer candidate; source {commit}; dirty={dirty}\n\
             Debian d-i {}; kernel/module ABI {KERNEL_ABI}; {} {}\n\
             Variant: {}; signed command line: {}\n\
             Signed FIT and Magneton DTBs checked. No physical hardware validation.\n\
             Installation and kernel-update acceptance: see docs/DEBIAN-INSTALLER.md and HANDOFF.md.\n",
            debian.version,
            firmware_lock.package,
            firmware_lock.version,
            variant.label(),
            variant.cmdline()
        ),
    )?;
    publish(repo, destination, &image, &compressed, &reports)
}

fn source_identity(root: &Path) -> Result<(String, bool)> {
    let git = |args: &[&str]| {
        let mut safe = OsString::from("safe.directory=");
        safe.push(root);
        Cmd::new("git")
            .arg("-c")
            .arg(safe)
            .arg("-C")
            .arg(root)
            .args(args)
            .text()
    };
    let commit = git(&["rev-parse", "HEAD"])?.trim().to_owned();
    let dirty = !git(&["status", "--porcelain"])?.trim().is_empty();
    Ok((commit, dirty))
}

fn file_hashes(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut hashes = BTreeMap::new();
    for relative in fsutil::walk(dir)? {
        let path = dir.join(&relative);
        if fs::metadata(&path).at(&path)?.is_file() {
            hashes.insert(
                relative.to_string_lossy().replace('\\', "/"),
                sha256_file(&path)?,
            );
        }
    }
    Ok(hashes)
}

/// Add Debian's firmware files, the package itself (installed into the target
/// by the post-base hook) and its copyright notice to the overlay.
fn stage_firmware(archive: &Path, overlay: &Path, work: &Path) -> Result<()> {
    let unpacked = work.join("firmware");
    Cmd::new("dpkg-deb")
        .arg("-x")
        .arg(archive)
        .arg(&unpacked)
        .run()?;
    fsutil::copy_tree(
        &unpacked.join("usr/lib/firmware"),
        &overlay.join("usr/lib/firmware"),
    )?;
    let packages = overlay.join("firmware");
    fs::create_dir(&packages).at(&packages)?;
    let name = archive
        .file_name()
        .ok_or_else(|| Error::invalid("firmware archive has no file name"))?;
    fs::copy(archive, packages.join(name)).at(archive)?;
    let notices = overlay.join("usr/share/doc/tillyos-installer");
    fs::create_dir_all(&notices).at(&notices)?;
    let copyright = unpacked.join("usr/share/doc/firmware-mediatek/copyright");
    fs::copy(&copyright, notices.join("firmware-copyright")).at(&copyright)?;
    Ok(())
}

/// Normalise modes and mtimes, append the overlay to Debian's initrd with
/// cpio (keeping its device nodes) and recompress for the kernel (CRC32 check).
pub fn append_overlay(overlay: &Path, ramdisk_xz: &[u8], work: &Path) -> Result<Vec<u8>> {
    let archive = work.join("initrd.cpio");
    let cpio = Cmd::new("xz")
        .args(["-dc", "-T1"])
        .stdin(ramdisk_xz.to_vec())
        .output()?;
    write(&archive, cpio)?;
    append_cpio(overlay, &archive)?;
    Cmd::new("xz")
        .args(["-c", "-6", "-T1", "--check=crc32"])
        .stdin(fsutil::read(&archive)?)
        .output()
}

/// Append `overlay` to an existing newc archive reproducibly.
pub fn append_cpio(overlay: &Path, archive: &Path) -> Result<()> {
    let paths = fsutil::walk(overlay)?;
    for relative in &paths {
        let path = overlay.join(relative);
        let mode = if fs::metadata(&path).at(&path)?.is_dir()
            || relative.extension().is_some_and(|e| e == "sh")
        {
            0o755
        } else {
            0o644
        };
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).at(&path)?;
    }
    // Checkout/copy times would otherwise make every build's initrd unique.
    if !paths.is_empty() {
        Cmd::new("touch")
            .args([
                "--no-dereference",
                &format!("--date=@{SOURCE_DATE_EPOCH}"),
                "--",
            ])
            .args(&paths)
            .cwd(overlay)
            .run()?;
    }
    let mut list = Vec::new();
    for relative in &paths {
        list.extend_from_slice(relative.as_os_str().as_encoded_bytes());
        list.push(0);
    }
    Cmd::new("cpio")
        .args([
            "--null",
            "-o",
            "--append",
            "--format=newc",
            "--reproducible",
            "--owner=0:0",
            "--quiet",
        ])
        .arg("--file")
        .arg(archive)
        .cwd(overlay)
        .stdin(list)
        .run()
}

/// Sign the FIT with the public ChromeOS developer keys, as Debian does.
fn sign(itb: &Path, cmdline: &str, work: &Path) -> Result<PathBuf> {
    let config = work.join("cmdline");
    write(&config, format!("{cmdline}\n"))?;
    // Same unused 512-byte stub as Debian's mkdepthcharge FIT packer.
    let bootloader = work.join("bootloader");
    write(&bootloader, [0u8; 512])?;
    let candidate = work.join("candidate.kernel");
    Cmd::new("vbutil_kernel")
        .arg("--pack")
        .arg(&candidate)
        .args(["--keyblock", &format!("{DEVKEYS}kernel.keyblock")])
        .args([
            "--signprivate",
            &format!("{DEVKEYS}kernel_data_key.vbprivk"),
        ])
        .args(["--version", "1", "--arch", "arm", "--vmlinuz"])
        .arg(itb)
        .arg("--config")
        .arg(&config)
        .arg("--bootloader")
        .arg(&bootloader)
        .run()?;
    let size = fs::metadata(&candidate).at(&candidate)?.len();
    ensure(size <= KERNEL_SECTORS * 512, || {
        format!("signed kernel ({size} bytes) exceeds the 256 MiB slot")
    })?;
    Ok(candidate)
}

/// New GPT: 256 MiB kernel slot (priority 1, tries 1, successful 1), then
/// Debian's unchanged data partition.
fn assemble(upstream: &Path, data: &gpt::Partition, candidate: &Path, image: &Path) -> Result<()> {
    File::create(image)
        .at(image)?
        .set_len(IMAGE_BYTES)
        .at(image)?;
    Cmd::new("cgpt").arg("create").arg(image).run()?;
    Cmd::new("cgpt").args(["boot", "-p"]).arg(image).run()?;
    Cmd::new("cgpt")
        .args([
            "add",
            "-i",
            "1",
            "-b",
            &KERNEL_FIRST.to_string(),
            "-s",
            &KERNEL_SECTORS.to_string(),
        ])
        .args([
            "-t",
            "kernel",
            "-l",
            "TillyOS installer",
            "-P",
            "1",
            "-T",
            "1",
            "-S",
            "1",
        ])
        .arg(image)
        .run()?;
    let data_first = KERNEL_FIRST + KERNEL_SECTORS;
    Cmd::new("cgpt")
        .args([
            "add",
            "-i",
            "2",
            "-b",
            &data_first.to_string(),
            "-s",
            &data.sectors().to_string(),
        ])
        .args(["-t", "basicdata", "-l", "Debian installer data"])
        .arg(image)
        .run()?;
    fsutil::copy_range(
        upstream,
        data.first * 512,
        data.sectors() * 512,
        image,
        data_first * 512,
    )?;
    let kernel_len = fs::metadata(candidate).at(candidate)?.len();
    fsutil::copy_range(candidate, 0, kernel_len, image, KERNEL_FIRST * 512)?;
    Ok(())
}

/// Diagnostic media: a FAT32 partition (Microsoft basic data, readable on
/// Windows) after Debian's data partition, 1 MiB aligned, for the overlay's
/// log writer. Formatted reproducibly by Debian's mkfs.fat.
fn add_log_partition(image: &Path, data_end: u64, work: &Path) -> Result<()> {
    let first = data_end.div_ceil(2048) * 2048;
    let image_sectors = IMAGE_BYTES / 512;
    ensure(first + LOG_SECTORS + 34 <= image_sectors, || {
        "diagnostic log partition does not fit in the image".into()
    })?;
    Cmd::new("cgpt")
        .args([
            "add",
            "-i",
            "3",
            "-b",
            &first.to_string(),
            "-s",
            &LOG_SECTORS.to_string(),
        ])
        .args(["-t", "basicdata", "-l", "TillyOS diagnostic logs"])
        .arg(image)
        .run()?;
    let fat = work.join("log.fat");
    Cmd::new("mkfs.fat")
        .args(["--invariant", "-F", "32", "-n", LOG_LABEL, "-C"])
        .arg(&fat)
        .arg((LOG_SECTORS / 2).to_string())
        .run()?;
    fsutil::copy_range(&fat, 0, LOG_SECTORS * 512, image, first * 512)
}

fn publish(
    repo: &Repo,
    destination: &Path,
    image: &Path,
    compressed: &Path,
    reports: &Path,
) -> Result<validate::Summary> {
    let parent = destination
        .parent()
        .ok_or_else(|| Error::invalid("output directory has no parent"))?;
    let staging = TempDir::new_in(parent, ".installer-pending-")?;
    let pending = staging.path().join("complete");
    fs::create_dir(&pending).at(&pending)?;
    let mut sums = String::new();
    for file in [image, compressed] {
        let name = file
            .file_name()
            .ok_or_else(|| Error::invalid("artifact has no file name"))?;
        let target = pending.join(name);
        fs::copy(file, &target).at(file)?;
        sums += &format!("{}  {}\n", sha256_file(&target)?, name.to_string_lossy());
    }
    fsutil::copy_tree(reports, &pending.join("reports"))?;
    let summary = validate::validate(
        repo,
        &pending.join(IMAGE_NAME),
        &pending.join("reports/validation"),
    )?;
    write(&pending.join("SHA256SUMS"), sums)?;
    fs::rename(&pending, destination).at(destination)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appended_overlay_is_independent_of_checkout_mtimes() -> Result<()> {
        let mut outputs = Vec::new();
        for date in ["@1000000000", "@1900000000"] {
            let dir = TempDir::new("tillyos-overlay-")?;
            let overlay = dir.path().join("overlay");
            fs::create_dir_all(overlay.join("etc")).at(&overlay)?;
            write(&overlay.join("etc/policy"), b"policy\n")?;
            write(&overlay.join("etc/hook.sh"), b"#!/bin/sh\n")?;
            Cmd::new("touch")
                .args(["--date", date, "etc", "etc/policy", "etc/hook.sh"])
                .cwd(&overlay)
                .run()?;
            let archive = dir.path().join("initrd.cpio");
            write(
                &archive,
                Cmd::new("cpio")
                    .args(["-o", "--format=newc", "--quiet"])
                    .output()?,
            )?;
            append_cpio(&overlay, &archive)?;
            outputs.push(fsutil::read(&archive)?);
        }
        assert_eq!(outputs[0], outputs[1]);
        let entries = crate::newc::parse(&outputs[0])?;
        let hook = entries
            .get("etc/hook.sh")
            .ok_or_else(|| Error::invalid("hook missing"))?;
        assert_eq!(hook.mode & 0o777, 0o755);
        let policy = entries
            .get("etc/policy")
            .ok_or_else(|| Error::invalid("policy missing"))?;
        assert_eq!(policy.mode & 0o777, 0o644);
        Ok(())
    }
}
