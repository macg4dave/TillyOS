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
use crate::initrd;
use crate::kernel;
use crate::pin;
use crate::policy::{
    DVD_MAX_BYTES, IMAGE_NAME, LOG_LABEL, LOG_WRITER, SOURCE_DATE_EPOCH, Variant,
    mkdepthcharge_cmdline,
};
use crate::process::Cmd;
use crate::repo::{InstallerLock, KernelLock, PackageLock, Repo, to_json};
use crate::validate;

const KERNEL_FIRST: u64 = 2048;
const KERNEL_SECTORS: u64 = 524_288; // 256 MiB
const LOG_SECTORS: u64 = 262_144; // 128 MiB

/// Stage messages on stderr with the elapsed time, so a long build (about 20
/// minutes under ARM64 emulation) shows where it is.
struct Progress(std::time::Instant);

impl Progress {
    fn start() -> Self {
        Self(std::time::Instant::now())
    }

    fn step(&self, what: &str) {
        let seconds = self.0.elapsed().as_secs();
        eprintln!("tillyos: [+{:02}:{:02}] {what}", seconds / 60, seconds % 60);
    }
}

#[derive(Serialize)]
struct Source<'a> {
    commit: &'a str,
    dirty: bool,
    debian: &'a InstallerLock,
    kernel: &'a KernelLock,
    firmware: &'a PackageLock,
    cursor: &'a PackageLock,
    overlay_sha256: &'a BTreeMap<String, String>,
    tillyos_packages_sha256: &'a BTreeMap<String, String>,
    dvd: DvdSource<'a>,
}

#[derive(Serialize)]
struct DvdSource<'a> {
    inrelease_sha256: &'a BTreeMap<String, String>,
    debian_packages: usize,
    udebs: usize,
    pool_bytes: u64,
    tillyos_packages: Vec<String>,
    iso_sha256: String,
}

/// Build into `destination`, which must not exist. Published only after
/// validation passes; a failed build leaves no output directory.
pub fn build(
    repo: &Repo,
    destination: &Path,
    variant: Variant,
    fetch: &(dyn Fetch + Sync),
) -> Result<validate::Summary> {
    ensure(!fsutil::path_occupied(destination)?, || {
        format!(
            "{} already exists; preserve it or choose a new directory",
            destination.display()
        )
    })?;
    let progress = Progress::start();
    progress.step("Checking the TillyOS packages and pinned inputs");
    crate::packages::check(repo)?;
    // Fail before downloading anything if a DVD input is missing.
    let dvd_lock = repo.dvd_packages_lock()?;
    let local_packages = crate::dvd::local_packages(repo)?;
    let (commit, dirty) = source_identity(&repo.root)?;
    let debian = repo.installer_lock()?;
    let upstream = acquire::installer(repo, fetch)?.join(acquire::INSTALLER_RAW);
    let firmware_lock = repo.firmware_lock()?;
    let dependencies = repo.downloads();
    let archive = acquire::package(&dependencies, &firmware_lock, fetch)?;
    let cursor_lock = repo.cursor_lock()?;
    let cursor_package = acquire::package(&dependencies, &cursor_lock, fetch)?;
    let kernel_lock = repo.kernel_lock()?;
    let kernel_cache = dependencies.join(format!("kernel-{}", kernel_lock.abi));
    let udebs = pin::fetch_udebs(&kernel_lock, &kernel_cache, fetch)?;
    let modules_package = pin::fetch_modules_package(&kernel_lock, &kernel_cache, fetch)?;

    progress.step("Extracting the Debian installer initrd");
    let work = TempDir::new("tillyos-installer-")?;
    let w = work.path();
    let upstream_parts = gpt::read(&upstream)?;
    ensure(upstream_parts.len() == 2, || {
        "official installer image must have kernel and data partitions".into()
    })?;
    // Debian's installer userland comes from the official image's initrd.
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
    let fit = Fdt::parse(&fsutil::read(&itb)?)?;
    let ramdisk = fit.require_prop("/images/ramdisk-1", "data")?;

    progress.step("Staging the TillyOS overlay, firmware and packages");
    let overlay = w.join("overlay");
    fsutil::copy_tree(&repo.overlay(), &overlay)?;
    let overlay_sha256 = file_hashes(&overlay)?;
    stage_firmware(&archive, &overlay, w)?;
    // netcfg's wpasupplicant-udeb supplies libnl. Use the same iw as the DVD.
    let iw = dvd_lock
        .packages
        .iter()
        .find(|p| p.package == "iw")
        .ok_or_else(|| Error::invalid("DVD lacks iw"))?;
    let package = crate::fetch::cached(
        &dependencies.join("dvd-pool"),
        iw.file_name()?,
        &format!("{}{}", dvd_lock.base_url, iw.filename),
        &iw.sha256,
        Some(iw.size),
        fetch,
    )?;
    let unpacked = w.join("iw");
    Cmd::new("dpkg-deb")
        .arg("-x")
        .arg(package)
        .arg(&unpacked)
        .run()?;
    for (source, target) in [
        ("usr/sbin/iw", IW),
        (
            "usr/share/doc/iw/copyright",
            "usr/share/doc/tillyos-installer/iw-copyright",
        ),
    ] {
        fs::copy(unpacked.join(source), overlay.join(target)).at(&unpacked)?;
    }
    stage_banner(repo, &overlay)?;
    Cmd::new("sh")
        .arg(repo.policy().join("build-panel.sh"))
        .arg(overlay.join("usr/lib/tillyos/progress-log.so"))
        .run()?;
    stage_cursors(&cursor_package, &overlay, w)?;
    let tillyos_packages = crate::packages::stage(repo, &overlay)?;
    stage_installer_ssh(&overlay, variant)?;
    if variant.has_log_volume() {
        stage_log_writer(&local_packages, &overlay, w)?;
    }
    progress.step("Assembling the initrd (backports kernel modules, xz)");
    let kernel = initrd::assemble(
        ramdisk,
        &kernel_lock.abi,
        &udebs,
        &modules_package,
        &overlay,
        w,
    )?;

    progress.step("Building and signing the Depthcharge kernel image");
    let candidate = depthcharge_image(&kernel, &kernel_lock.abi, variant, w)?;
    let image = w.join(IMAGE_NAME);
    let extra = crate::dvd::Extra {
        kernel: &kernel_lock,
        kernel_udebs: &udebs,
        firmware: &firmware_lock,
        firmware_deb: &archive,
        local: &local_packages,
    };
    progress.step("Building the DVD package partition");
    let iso = crate::dvd::stage(repo, &dvd_lock, &extra, fetch, w)?;
    let iso_sectors = fs::metadata(&iso).at(&iso)?.len().div_ceil(512);
    let dvd_source = DvdSource {
        inrelease_sha256: &dvd_lock.inrelease_sha256,
        debian_packages: dvd_lock.packages.len(),
        udebs: dvd_lock.udebs.len(),
        pool_bytes: crate::dvd::pool_bytes(&dvd_lock),
        tillyos_packages: local_packages
            .iter()
            .filter_map(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect(),
        iso_sha256: sha256_file(&iso)?,
    };
    let data_end = KERNEL_FIRST + KERNEL_SECTORS + iso_sectors;
    // Package and log partitions, 1 MiB aligned, and room for the backup GPT.
    let mut end = data_end.div_ceil(2048) * 2048;
    if variant.has_log_volume() {
        end += LOG_SECTORS;
    }
    let image_bytes = (end + 2048) * 512;
    ensure(image_bytes <= DVD_MAX_BYTES, || {
        format!("the image would be {image_bytes} bytes, over the {DVD_MAX_BYTES}-byte limit")
    })?;
    progress.step("Assembling the disk image");
    assemble(&iso, iso_sectors, &candidate, &image, image_bytes)?;
    if variant.has_log_volume() {
        add_log_partition(&image, data_end, image_bytes, w)?;
    }

    progress.step("Writing the build reports");
    let reports = w.join("reports");
    kernel::inspect(&candidate, &reports)?;
    Cmd::new("cgpt")
        .arg("show")
        .arg(&image)
        .stdout_to(&reports.join("gpt.txt"))?;
    Cmd::new("dpkg-query")
        .arg("-W")
        .stdout_to(&reports.join("host-packages.tsv"))?;
    Cmd::new("lsinitramfs")
        .arg(&kernel.initrd)
        .stdout_to(&reports.join("initrd-files.txt"))?;
    progress.step("Compressing the image (zstd)");
    let compressed = w.join(format!("{IMAGE_NAME}.zst"));
    Cmd::new("zstd")
        .args(["-q", "-T0", "-10"])
        .arg(&image)
        .arg("-o")
        .arg(&compressed)
        .run()?;
    let bytes = fs::metadata(&compressed).at(&compressed)?.len();
    crate::policy::check_download_size(bytes)?;
    let source = Source {
        commit: &commit,
        dirty,
        debian: &debian,
        kernel: &kernel_lock,
        firmware: &firmware_lock,
        cursor: &cursor_lock,
        overlay_sha256: &overlay_sha256,
        tillyos_packages_sha256: &tillyos_packages,
        dvd: dvd_source,
    };
    write(&reports.join("source.json"), to_json(&source)?)?;
    write(
        &reports.join("build-report.txt"),
        format!(
            "TillyOS DVD installer candidate; source {commit}; dirty={dirty}
             Debian d-i {} userland; kernel {} {} ({}); {} {}
             Compressed installer: {bytes} bytes
             Package archive: {} Debian packages, {} udebs, {} TillyOS packages
             Variant: {}; signed command line: {}
             Signed FIT and Magneton DTBs checked. No physical hardware validation.
             Installation and kernel-update acceptance: see docs/DEBIAN-INSTALLER.md.
",
            debian.version,
            kernel_lock.abi,
            kernel_lock.version,
            kernel_lock.suite,
            firmware_lock.package,
            firmware_lock.version,
            dvd_lock.packages.len(),
            dvd_lock.udebs.len() + kernel_lock.udebs.len(),
            local_packages.len(),
            variant.label(),
            variant.cmdline()
        ),
    )?;
    progress.step("Validating and publishing the image");
    let summary = publish(repo, destination, &image, &compressed, &reports)?;
    progress.step("Done");
    Ok(summary)
}

/// Build and sign the boot image the way Debian's installer build does
/// (`depthchargectl build`, ChromeOS developer keys), for every Chromebook
/// DTB of the kernel (`arm64-generic` board), with the policy command line.
fn depthcharge_image(
    kernel: &initrd::Kernel,
    abi: &str,
    variant: Variant,
    work: &Path,
) -> Result<PathBuf> {
    let cmdline = mkdepthcharge_cmdline(variant.cmdline())
        .ok_or_else(|| Error::invalid("signed command line must start with kern_guid=%U"))?;
    let output = work.join("candidate.kernel");
    Cmd::new("depthchargectl")
        .args([
            "build",
            "--board",
            "arm64-generic",
            "--kernel-release",
            abi,
            "--kernel",
        ])
        .arg(&kernel.vmlinuz)
        .arg("--initramfs")
        .arg(&kernel.initrd)
        .arg("--fdtdir")
        .arg(&kernel.fdtdir)
        .args(["--root", "none", "--kernel-cmdline", cmdline, "--output"])
        .arg(&output)
        .env("SOURCE_DATE_EPOCH", SOURCE_DATE_EPOCH.to_string())
        .run()?;
    let size = fs::metadata(&output).at(&output)?.len();
    ensure(size <= KERNEL_SECTORS * 512, || {
        format!("signed kernel ({size} bytes) exceeds the 256 MiB slot")
    })?;
    Ok(output)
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

/// Only media built for diagnostics preseed Debian Installer's SSH service.
fn stage_installer_ssh(overlay: &Path, variant: Variant) -> Result<()> {
    if !variant.has_log_volume() {
        return Ok(());
    }
    let path = overlay.join("preseed.cfg");
    let source = fsutil::read_text(&path)?;
    write(&path, diagnostic_preseed(&source)?)
}

pub(crate) fn diagnostic_preseed(source: &str) -> Result<String> {
    let modules = source
        .lines()
        .find(|line| line.starts_with("d-i anna/choose_modules string "))
        .ok_or_else(|| Error::invalid("installer preseed is missing anna/choose_modules"))?;
    let source = source.replacen(modules, &format!("{modules}, network-console"), 1);
    // Answer both password questions and mark the start note seen so that the
    // local installation can carry on without an SSH client.
    Ok(format!(
        "{}\nd-i network-console/password password tillyos\n\
             d-i network-console/password-again password tillyos\n\
             d-i network-console/start note\n",
        source.trim_end()
    ))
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

/// Render the TillyOS banners over the graphical installer's. Debian's
/// `logo_installer*.png` are symlinks to these names, and its
/// `logo_debian.ini` stretches the 800×75 banner's edge columns to the screen
/// width, so the masters keep plain edges. The dark one is for the installer's
/// high-contrast theme.
fn stage_banner(repo: &Repo, overlay: &Path) -> Result<()> {
    let graphics = overlay.join("usr/share/graphics");
    fs::create_dir_all(&graphics).at(&graphics)?;
    let banners = repo.root.join("images/banners");
    for (master, name) in [
        ("tillyos-installer.svg", "logo_debian.png"),
        ("tillyos-installer-dark.svg", "logo_debian_dark.png"),
    ] {
        Cmd::new("rsvg-convert")
            .args(["-w", "800", "-h", "75", "-o"])
            .arg(graphics.join(name))
            .arg(banners.join(master))
            .run()?;
    }
    Ok(())
}

/// Add the pinned Adwaita cursors (the installed desktop's) to the overlay.
/// Debian's installer has libXcursor but no cursor theme, so it falls back to
/// X's small core cursor; S63tillyos-frontend selects this theme and its size.
/// `cp -a` keeps the theme's alias symlinks, which cpio stores as symlinks.
fn stage_cursors(package: &Path, overlay: &Path, work: &Path) -> Result<()> {
    let unpacked = work.join("cursor-theme");
    Cmd::new("dpkg-deb")
        .arg("-x")
        .arg(package)
        .arg(&unpacked)
        .run()?;
    let theme = overlay.join("usr/share/icons/Adwaita");
    fs::create_dir_all(&theme).at(&theme)?;
    let source = unpacked.join("usr/share/icons/Adwaita");
    Cmd::new("cp")
        .arg("-a")
        .arg(source.join("cursors"))
        .arg(source.join("index.theme"))
        .arg("--")
        .arg(&theme)
        .run()?;
    let notices = overlay.join("usr/share/doc/tillyos-installer");
    fs::create_dir_all(&notices).at(&notices)?;
    let copyright = unpacked.join("usr/share/doc/adwaita-icon-theme/copyright");
    fs::copy(&copyright, notices.join("adwaita-icon-theme-copyright")).at(&copyright)?;
    Ok(())
}

fn stage_log_writer(packages: &[PathBuf], overlay: &Path, work: &Path) -> Result<()> {
    let package = packages
        .iter()
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("tillyos-tools_") && name.ends_with("_arm64.deb")
                })
        })
        .ok_or_else(|| Error::invalid("diagnostic media need an ARM64 tillyos-tools package"))?;
    let extracted = work.join("diagnostic-tools");
    Cmd::new("dpkg-deb")
        .arg("-x")
        .arg(package)
        .arg(&extracted)
        .run()?;
    let writer = extracted.join(LOG_WRITER);
    ensure(writer.is_file(), || {
        "tillyos-tools has no diagnostic writer; rebuild the ARM64 packages".into()
    })?;
    fs::copy(&writer, overlay.join(LOG_WRITER)).at(&writer)?;
    Ok(())
}

/// The installer's copy of Debian's iw, run by the pre-pkgsel hook.
pub(crate) const IW: &str = "usr/lib/tillyos/iw";

/// Staged programs the installer runs by path; hooks are `*.sh`.
const PROGRAMS: [&str; 2] = [LOG_WRITER, IW];

/// The initrd mode of a file or directory the build adds. Modes come from
/// these rules, not the checkout: a Windows bind mount marks every file
/// executable, and a program missing from them fails only on the device.
pub(crate) fn initrd_mode(relative: &Path, is_dir: bool) -> u32 {
    if is_dir
        || relative.extension().is_some_and(|e| e == "sh")
        || PROGRAMS
            .iter()
            .any(|program| relative == Path::new(program))
    {
        0o755
    } else {
        0o644
    }
}

/// Append `overlay` to an existing newc archive reproducibly.
pub fn append_cpio(overlay: &Path, archive: &Path) -> Result<()> {
    let paths = fsutil::walk(overlay)?;
    for relative in &paths {
        let path = overlay.join(relative);
        // cpio stores a symlink as a link; chmod would follow it.
        let metadata = fs::symlink_metadata(&path).at(&path)?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        let mode = initrd_mode(relative, metadata.is_dir());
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

/// New GPT: 256 MiB kernel slot (priority 1, tries 1, successful 1), then
/// the package archive (`iso`, ISO 9660, `iso_sectors` long).
fn assemble(
    iso: &Path,
    iso_sectors: u64,
    candidate: &Path,
    image: &Path,
    image_bytes: u64,
) -> Result<()> {
    File::create(image)
        .at(image)?
        .set_len(image_bytes)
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
            &iso_sectors.to_string(),
        ])
        .args(["-t", "basicdata", "-l", "TillyOS DVD packages"])
        // Bit 63: Windows assigns no drive letter to this volume (and does
        // not offer to format it). cgpt -A takes the upper 16 attribute bits.
        .args(["-A", "0x8000"])
        .arg(image)
        .run()?;
    fsutil::copy_range(iso, 0, iso_sectors * 512, image, data_first * 512)?;
    let kernel_len = fs::metadata(candidate).at(candidate)?.len();
    fsutil::copy_range(candidate, 0, kernel_len, image, KERNEL_FIRST * 512)?;
    Ok(())
}

/// Diagnostic media: a FAT32 partition (Microsoft basic data, readable on
/// Windows) after the package partition, 1 MiB aligned, for the overlay's
/// log writer. Formatted reproducibly by Debian's mkfs.fat.
fn add_log_partition(image: &Path, data_end: u64, image_bytes: u64, work: &Path) -> Result<()> {
    let first = data_end.div_ceil(2048) * 2048;
    let image_sectors = image_bytes / 512;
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
    fsutil::publish_directory(&pending, destination)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every program the installer runs by its /usr/lib/tillyos path must be
    /// executable in the initrd. A staged iw without the execute bit only
    /// logged "Could not disable Wi-Fi power saving" on the Chromebook.
    #[test]
    fn programs_the_installer_runs_are_executable() -> Result<()> {
        let repo = Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        let overlay = repo.overlay();
        let mut texts = vec![include_str!("initrd.rs").to_owned()];
        for relative in fsutil::walk(&overlay)? {
            let path = overlay.join(&relative);
            if !path.is_file() {
                continue;
            }
            let text = fs::read(&path).at(&path)?;
            if !text.contains(&0) {
                texts.push(String::from_utf8_lossy(&text).into_owned());
            }
        }
        let mut programs = BTreeMap::new();
        for text in &texts {
            for line in text.lines() {
                for (index, _) in line.match_indices("/usr/lib/tillyos/") {
                    let name: String = line[index + 1..]
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || "/._-".contains(*c))
                        .collect();
                    // A shared library (dlopen) or a sourced script.
                    let sourced =
                        line[..index].trim_end().ends_with(" .") || line[..index].trim_end() == ".";
                    if !name.ends_with(".so") && !sourced && !line[..index].ends_with("overlay") {
                        programs.insert(name, line.trim().to_owned());
                    }
                }
            }
        }
        for program in [IW, LOG_WRITER, "usr/lib/tillyos/network-choice.sh"] {
            assert!(programs.contains_key(program), "{programs:?}");
        }
        for (program, line) in &programs {
            assert_eq!(
                initrd_mode(Path::new(program), false),
                0o755,
                "{program} is run by `{line}` but would not be executable"
            );
        }
        assert_eq!(
            initrd_mode(Path::new("usr/lib/tillyos/progress-log.so"), false),
            0o644
        );
        assert_eq!(initrd_mode(Path::new("etc/policy"), false), 0o644);
        Ok(())
    }

    #[test]
    fn diagnostic_preseed_enables_ssh_without_replacing_installer_modules() -> Result<()> {
        let repo = Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        let original = fsutil::read_text(&repo.overlay().join("preseed.cfg"))?;
        assert!(!original.contains("network-console"));
        let modules = original
            .lines()
            .find(|line| line.starts_with("d-i anna/choose_modules string "))
            .ok_or_else(|| Error::invalid("installer preseed is missing anna/choose_modules"))?;
        let dir = TempDir::new("tillyos-diagnostic-ssh-")?;
        let preseed = dir.path().join("preseed.cfg");
        write(&preseed, &original)?;
        for normal in [Variant::Standard, Variant::Text] {
            stage_installer_ssh(dir.path(), normal)?;
            assert_eq!(fsutil::read_text(&preseed)?, original);
        }
        stage_installer_ssh(dir.path(), Variant::DebugVol)?;
        let staged = fsutil::read_text(&preseed)?;
        assert_eq!(
            staged
                .lines()
                .filter(|line| line.starts_with("d-i anna/choose_modules "))
                .collect::<Vec<_>>(),
            [format!("{modules}, network-console")]
        );
        let answers: Vec<_> = staged
            .lines()
            .filter(|line| line.starts_with("d-i network-console/"))
            .collect();
        assert_eq!(
            answers,
            [
                "d-i network-console/password password tillyos",
                "d-i network-console/password-again password tillyos",
                "d-i network-console/start note",
            ]
        );
        Ok(())
    }

    #[test]
    fn appended_overlay_is_independent_of_checkout_mtimes() -> Result<()> {
        let mut outputs = Vec::new();
        for date in ["@1000000000", "@1900000000"] {
            let dir = TempDir::new("tillyos-overlay-")?;
            let overlay = dir.path().join("overlay");
            fs::create_dir_all(overlay.join("etc")).at(&overlay)?;
            fs::create_dir_all(overlay.join("usr/lib/tillyos")).at(&overlay)?;
            // As a Windows bind mount shows it: executable.
            let policy = overlay.join("etc/policy");
            write(&policy, b"policy\n")?;
            fs::set_permissions(&policy, fs::Permissions::from_mode(0o755)).at(&policy)?;
            write(&overlay.join("etc/hook.sh"), b"#!/bin/sh\n")?;
            write(&overlay.join(IW), b"\x7fELF")?;
            Cmd::new("touch")
                .args([
                    "--date",
                    date,
                    "etc",
                    "etc/policy",
                    "etc/hook.sh",
                    "usr",
                    "usr/lib",
                    "usr/lib/tillyos",
                    IW,
                ])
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
        let iw = entries
            .get(IW)
            .ok_or_else(|| Error::invalid("iw missing"))?;
        assert_eq!(iw.mode & 0o777, 0o755);
        Ok(())
    }
}
