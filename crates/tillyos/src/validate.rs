//! Read-only structural validation of TillyOS installer media (regular files).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::Path;
use std::thread;

use serde::Serialize;

use crate::error::{Error, IoContext, Result, ensure};
use crate::fdt::Fdt;
use crate::fsutil::{self, TempDir, sha256_file, write};
use crate::gpt::{self, Partition};
use crate::kernel;
use crate::media::diagnostic_preseed;
use crate::newc::{self, Entry};
use crate::policy::{DVD_VOLUME_ID, LOG_LABEL, REQUIRED_INSTALLER_PARAMS, Variant, missing_params};
use crate::process::Cmd;
use crate::repo::{PackageLock, PoolFile, Repo, to_json};

const DVD_UDEB_INDEX: &str = "main/debian-installer/binary-arm64/Packages.gz";
const DVD_MAIN_INDEX: &str = "main/binary-arm64/Packages.gz";

/// Extract `path` (relative to its root) from the package partition. The
/// partition is copied out once per `work` directory.
fn dvd_file(image: &Path, part: &Partition, path: &str, work: &Path) -> Result<std::path::PathBuf> {
    let iso = work.join("packages.iso");
    if !iso.exists() {
        fsutil::copy_sectors(image, part.first, part.sectors(), &iso)?;
    }
    let extracted = work.join("dvd-files").join(path);
    if let Some(parent) = extracted.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    Cmd::new("xorriso")
        .arg("-indev")
        .arg(&iso)
        .args(["-osirrox", "on", "-extract"])
        .arg(format!("/{path}"))
        .arg(&extracted)
        .run()?;
    Ok(extracted)
}

#[derive(Serialize)]
struct Report<'a> {
    image: String,
    sha256: String,
    size: u64,
    gpt_partitions: &'a [Partition],
    signed_cmdline: &'a str,
    module_abi: &'a str,
    modules_checked: usize,
    fit_hashes_checked: usize,
    firmware_entries: usize,
    physical_boot: &'a str,
    installation: &'a str,
    kernel_updates: &'a str,
}

pub struct Summary {
    pub image_sha256: String,
    pub modules: usize,
    pub fit_hashes: usize,
}

/// Validate `image` against the repository's overlay policy; write reports.
pub fn validate(repo: &Repo, image: &Path, reports: &Path) -> Result<Summary> {
    let meta = fs::metadata(image).at(image)?;
    ensure(meta.is_file(), || "expected a regular image file".into())?;
    let parts = gpt::read_contiguous(image)?;
    ensure(parts.len() >= 2 && parts[0].is_chromeos_kernel(), || {
        "expected a ChromeOS kernel partition followed by a data partition".into()
    })?;
    ensure(
        parts[0].priority() == 1 && parts[0].tries() == 1 && parts[0].successful(),
        || "installer kernel priority/tries/successful must be 1/1/1".into(),
    )?;
    ensure(parts[1].attributes == 1u64 << 63, || {
        "installer data partition must have only the Windows no-drive-letter attribute".into()
    })?;
    check_package_partition(image, &parts[1])?;
    fs::create_dir_all(reports).at(reports)?;

    let work = TempDir::new("tillyos-validate-")?;
    let packed = work.path().join("kernel");
    fsutil::copy_sectors(image, parts[0].first, parts[0].sectors(), &packed)?;
    let kernel = kernel::inspect(&packed, reports)?;
    let missing = missing_params(&kernel.cmdline, &REQUIRED_INSTALLER_PARAMS);
    ensure(missing.is_empty(), || {
        format!("signed boot parameters missing: {}", missing.join(" "))
    })?;
    let variant = Variant::from_cmdline(&kernel.cmdline).ok_or_else(|| {
        Error::invalid(format!(
            "signed command line matches no TillyOS variant: {}",
            kernel.cmdline
        ))
    })?;
    if variant.has_log_volume() {
        ensure(parts.len() == 3, || {
            "media with log capture must have a third (log) partition".into()
        })?;
        check_log_partition(image, &parts[2])?;
    } else {
        ensure(parts.len() == 2, || {
            "media without log capture must have exactly two partitions".into()
        })?;
    }
    let fit_hashes = check_fit_hashes(&kernel.fit)?;

    let ramdisk = kernel.fit.require_prop("/images/ramdisk-1", "data")?;
    let cpio = Cmd::new("xz")
        .args(["-dc", "-T1"])
        .stdin(ramdisk.to_vec())
        .output()?;
    let entries = newc::parse(&cpio)?;
    drop(cpio);
    check_usrmerge(&entries)?;
    check_frontends(&entries)?;
    check_overlay(&repo.overlay(), &entries, variant)?;
    check_target_firmware_package(&entries, &repo.firmware_lock()?)?;
    let writer = entries.get(crate::policy::LOG_WRITER);
    ensure(
        if variant.has_log_volume() {
            writer.is_some_and(|entry| entry.is_regular_file() && entry.mode & 0o111 != 0)
        } else {
            writer.is_none()
        },
        || "diagnostic writer does not match the installer logging policy".into(),
    )?;
    ensure(
        entries
            .get(crate::media::IW)
            .is_some_and(|entry| entry.is_regular_file() && entry.mode & 0o111 != 0),
        || format!("{} is missing or not executable", crate::media::IW),
    )?;
    let (package_names, package_version) = crate::packages::expected(repo)?;
    ensure(
        entries
            .get(crate::packages::NAMES_FILE)
            .is_some_and(|entry| {
                entry.is_regular_file()
                    && entry.data == crate::packages::names_file(&package_names).as_bytes()
            }),
        || {
            format!(
                "{} does not name the TillyOS packages",
                crate::packages::NAMES_FILE
            )
        },
    )?;
    let main_index = dvd_file(
        image,
        &parts[1],
        &format!("dists/{}/{DVD_MAIN_INDEX}", crate::dvd::SUITE),
        work.path(),
    )?;
    crate::packages::check_indexed(
        &package_names,
        &package_version,
        &Cmd::new("gzip")
            .args(["-dc", "--"])
            .arg(&main_index)
            .text()?,
    )?;
    let abi = repo.kernel_lock()?.abi;
    let modules = check_modules(&entries, &abi)?;
    let wireless = crate::wireless::check(&entries, &abi, &kernel.fit, || {
        check_dvd_authentication(repo, image, &parts[1], work.path())
    })?;
    write(&reports.join("wireless.json"), to_json(&wireless)?)?;
    for name in ["usr/sbin/blockdev", "usr/sbin/blkid", "usr/bin/udevadm"] {
        ensure(entries.contains_key(name), || {
            format!("missing media guard dependency: {name}")
        })?;
    }
    let status = entries
        .get("var/lib/dpkg/status")
        .ok_or_else(|| Error::invalid("installer udeb status missing"))?;
    // Debian's offline flavour: what finds and reads the package partition.
    let udebs = String::from_utf8_lossy(&status.data);
    for udeb in ["cdrom-detect", "cdrom-retriever", "load-cdrom"] {
        ensure(udebs.contains(&format!("Package: {udeb}\n")), || {
            format!("installer initrd lacks {udeb}; DVD media need Debian's cdrom flavour")
        })?;
    }
    write(&reports.join("udeb-status"), &status.data)?;
    let firmware_entries = entries.keys().filter(|n| n.contains("/firmware/")).count();
    let report = Report {
        image: image
            .file_name()
            .ok_or_else(|| Error::invalid("installer image has no file name"))?
            .to_string_lossy()
            .into_owned(),
        sha256: sha256_file(image)?,
        size: meta.len(),
        gpt_partitions: &parts,
        signed_cmdline: &kernel.cmdline,
        module_abi: &abi,
        modules_checked: modules,
        fit_hashes_checked: fit_hashes,
        firmware_entries,
        physical_boot: "NOT RUN",
        installation: "NOT RUN",
        kernel_updates: "NOT RUN",
    };
    write(&reports.join("validation.json"), to_json(&report)?)?;
    Ok(Summary {
        image_sha256: report.sha256,
        modules,
        fit_hashes,
    })
}

// Microsoft basic data, as written by cgpt for both data partitions.
const BASIC_DATA: [u8; 16] = [
    0xa2, 0xa0, 0xd0, 0xeb, 0xe5, 0xb9, 0x33, 0x44, 0x87, 0xc0, 0x68, 0xb6, 0xb7, 0x26, 0x99, 0xc7,
];

/// Read a filesystem header only if it lies entirely inside its GPT entry.
fn read_header<const N: usize>(image: &Path, part: &Partition, offset: u64) -> Result<[u8; N]> {
    ensure(part.type_guid == BASIC_DATA, || {
        "expected a Microsoft basic data partition".into()
    })?;
    ensure(offset + N as u64 <= part.sectors() * 512, || {
        "filesystem header outside partition".into()
    })?;
    let mut data = [0; N];
    fs::File::open(image)
        .at(image)?
        .read_exact_at(&mut data, part.first * 512 + offset)
        .at(image)?;
    Ok(data)
}

fn check_package_partition(image: &Path, part: &Partition) -> Result<()> {
    let descriptor = read_header::<2048>(image, part, 32768)?;
    check_iso_descriptor(&descriptor)?;
    // ISO 9660 records the volume space size in both byte orders.
    let blocks = u32::from_le_bytes(descriptor[80..].as_chunks::<4>().0[0]);
    ensure(
        descriptor[84..88] == blocks.to_be_bytes()
            && descriptor[128..132] == [0, 8, 8, 0]
            && blocks >= 17
            && u64::from(blocks) * 4 <= part.sectors(),
        || "invalid ISO 9660 volume size for package partition".into(),
    )
}

/// Debian's CD/DVD initrd can load wireless authentication from the package
/// partition. Verify that package from the image itself against the DVD pin.
fn check_dvd_authentication(
    repo: &Repo,
    image: &Path,
    part: &Partition,
    work: &Path,
) -> Result<()> {
    let lock = repo.dvd_packages_lock()?;
    let mut candidates = lock
        .udebs
        .iter()
        .filter(|pin| pin.package == "wpasupplicant-udeb");
    let pin = candidates
        .next()
        .filter(|_| candidates.next().is_none())
        .ok_or_else(|| Error::invalid("DVD lock must pin exactly one wpasupplicant-udeb"))?;
    check_dvd_wpa_package(image, part, pin, work)
}

fn check_dvd_wpa_package(
    image: &Path,
    part: &Partition,
    pin: &PoolFile,
    work: &Path,
) -> Result<()> {
    let package = dvd_file(image, part, &pin.filename, work)?;
    let index = dvd_file(
        image,
        part,
        &format!("dists/{}/{DVD_UDEB_INDEX}", crate::dvd::SUITE),
        work,
    )?;
    let meta = fs::symlink_metadata(&package).at(&package)?;
    ensure(
        meta.is_file() && meta.len() == pin.size && sha256_file(&package)? == pin.sha256,
        || "DVD wpasupplicant-udeb differs from the pinned package".into(),
    )?;
    let packages = Cmd::new("gzip").args(["-dc", "--"]).arg(&index).text()?;
    let packages = crate::pin::parse_packages(&packages);
    ensure(
        packages.get(&pin.package).is_some_and(|entry| {
            entry.get("Filename") == Some(&pin.filename)
                && entry.get("Version") == Some(&pin.version)
                && entry.get("SHA256") == Some(&pin.sha256)
        }),
        || "DVD udeb index does not advertise the pinned wpasupplicant-udeb".into(),
    )?;
    let unpacked = work.join("wpa-package");
    Cmd::new("dpkg-deb")
        .arg("-x")
        .arg(&package)
        .arg(&unpacked)
        .run()?;
    ensure(
        ["sbin/wpa_supplicant", "usr/sbin/wpa_supplicant"]
            .iter()
            .any(|path| {
                fs::symlink_metadata(unpacked.join(path)).is_ok_and(|meta| {
                    meta.is_file() && meta.len() > 0 && meta.permissions().mode() & 0o111 != 0
                })
            }),
        || "DVD wpasupplicant-udeb lacks a populated wpa_supplicant executable".into(),
    )
}

fn check_iso_descriptor(descriptor: &[u8]) -> Result<()> {
    ensure(
        descriptor.len() >= 72 && &descriptor[..6] == b"\x01CD001",
        || "package partition is not an ISO 9660 volume".into(),
    )?;
    let volume = String::from_utf8_lossy(&descriptor[40..72]);
    ensure(volume.trim_end() == DVD_VOLUME_ID, || {
        format!(
            "package partition volume is {:?}, expected {DVD_VOLUME_ID}",
            volume.trim_end()
        )
    })
}

/// Microsoft basic data partition holding a FAT32 file system labelled LOG_LABEL.
fn check_log_partition(image: &Path, part: &Partition) -> Result<()> {
    let boot = read_header::<512>(image, part, 0)?;
    check_fat32_label(&boot)?;
    let sectors = u32::from_le_bytes(boot[32..].as_chunks::<4>().0[0]);
    ensure(
        boot[11..13] == 512u16.to_le_bytes() && sectors > 0 && u64::from(sectors) <= part.sectors(),
        || "invalid FAT32 volume size for log partition".into(),
    )
}

/// FAT32 boot sector with the expected volume label.
fn check_fat32_label(sector: &[u8]) -> Result<()> {
    let ok = sector.len() >= 512
        && sector[510..512] == [0x55, 0xaa]
        && &sector[82..90] == b"FAT32   "
        && sector[71..82] == *format!("{LOG_LABEL:<11}").as_bytes();
    ensure(ok, || {
        format!("log partition is not FAT32 labelled {LOG_LABEL}")
    })
}

/// Recompute every FIT payload hash; only crc32 is used by Debian's FIT.
fn check_fit_hashes(fit: &Fdt) -> Result<usize> {
    let mut checked = 0;
    for image in &fit.require("/images")?.children {
        let before = checked;
        let data = image
            .prop("data")
            .ok_or_else(|| Error::invalid(format!("FIT image {} has no data", image.name)))?;
        for hash in image.children.iter().filter(|c| c.name.starts_with("hash")) {
            let algo = hash.prop_str("algo").unwrap_or("");
            let actual = match algo {
                "crc32" => crc32fast::hash(data).to_be_bytes().to_vec(),
                other => {
                    return Err(Error::invalid(format!(
                        "FIT image {}: unsupported hash algorithm '{other}'",
                        image.name
                    )));
                }
            };
            ensure(hash.prop("value") == Some(actual.as_slice()), || {
                format!("FIT payload hash mismatch: {}", image.name)
            })?;
            checked += 1;
        }
        ensure(checked > before, || {
            format!("FIT image {} has no payload hash", image.name)
        })?;
    }
    ensure(checked > 0, || "FIT has no payload hashes".into())?;
    Ok(checked)
}

fn check_usrmerge(entries: &BTreeMap<String, Entry>) -> Result<()> {
    for name in ["lib", "bin", "sbin"] {
        let ok = entries
            .get(name)
            .is_some_and(|e| e.is_symlink() && e.data == format!("usr/{name}").as_bytes());
        ensure(ok, || format!("broken usrmerge symlink: {name}"))?;
    }
    Ok(())
}

/// The graphical frontend, Xorg and both text frontends it falls back to.
fn check_frontends(entries: &BTreeMap<String, Entry>) -> Result<()> {
    for name in [
        "usr/lib/cdebconf/frontend/gtk.so",
        "usr/lib/tillyos/progress-log.so",
        "usr/lib/cdebconf/frontend/newt.so",
        "usr/lib/cdebconf/frontend/text.so",
        "usr/lib/debian-installer.d/S62Xorg",
        "usr/bin/Xorg",
    ] {
        ensure(
            entries.get(name).is_some_and(Entry::is_regular_file),
            || format!("installer frontend file missing from initrd: {name}"),
        )?;
    }
    Ok(())
}

/// Every overlay file matches the signed variant's expected bytes; hooks are executable.
fn check_overlay(
    overlay: &Path,
    entries: &BTreeMap<String, Entry>,
    variant: Variant,
) -> Result<()> {
    for relative in fsutil::walk(overlay)? {
        let path = overlay.join(&relative);
        if !fs::metadata(&path).at(&path)?.is_file() {
            continue;
        }
        let name = relative
            .to_str()
            .ok_or_else(|| Error::invalid("non-UTF-8 overlay path"))?
            .replace('\\', "/");
        let entry = entries
            .get(&name)
            .ok_or_else(|| Error::invalid(format!("overlay file missing from initrd: {name}")))?;
        ensure(entry.is_regular_file(), || {
            format!("overlay entry is not a regular file in initrd: {name}")
        })?;
        let expected = if name == "preseed.cfg" && variant.has_log_volume() {
            diagnostic_preseed(&fsutil::read_text(&path)?)?.into_bytes()
        } else {
            fsutil::read(&path)?
        };
        ensure(entry.data == expected, || {
            format!("overlay file changed in initrd: {name}")
        })?;
        if name.ends_with(".sh") {
            ensure(entry.mode & 0o111 == 0o111, || {
                format!("overlay hook not executable: {name}")
            })?;
        }
    }
    Ok(())
}

/// Module ABI and driver-declared MT7921 firmware.
fn check_modules(entries: &BTreeMap<String, Entry>, abi: &str) -> Result<usize> {
    let tree = format!("usr/lib/modules/{abi}/");
    let modules: Vec<_> = entries
        .iter()
        .filter(|(name, _)| name.ends_with(".ko") || name.ends_with(".ko.xz"))
        .collect();
    ensure(!modules.is_empty(), || "no installer modules".into())?;
    // Each XZ invocation is single-threaded. Bound the number of simultaneous
    // invocations so large initrds do not monopolise the build host.
    let workers = thread::available_parallelism().map_or(1, |count| count.get().min(4));
    let per_worker = modules.len().div_ceil(workers);
    let required_firmware = thread::scope(|scope| {
        let workers = modules
            .chunks(per_worker)
            .map(|chunk| {
                let tree = &tree;
                thread::Builder::new()
                    .spawn_scoped(scope, move || check_module_group(chunk, abi, tree))
                    .map_err(|error| {
                        Error::invalid(format!("cannot start module validation: {error}"))
                    })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut firmware = BTreeSet::new();
        for worker in workers {
            firmware.extend(
                worker
                    .join()
                    .map_err(|_| Error::invalid("module validation worker panicked"))??,
            );
        }
        Ok(firmware)
    })?;
    ensure(!required_firmware.is_empty(), || {
        "MT7921 driver firmware declarations missing".into()
    })?;
    check_firmware(entries, &required_firmware)?;
    Ok(modules.len())
}

fn check_module_group(
    modules: &[(&String, &Entry)],
    abi: &str,
    tree: &str,
) -> Result<BTreeSet<String>> {
    let mut required_firmware = BTreeSet::new();
    for &(name, entry) in modules {
        ensure(name.starts_with(tree), || {
            format!("module outside the {abi} tree: {name}")
        })?;
        ensure(entry.is_regular_file(), || {
            format!("module is not a regular file: {name}")
        })?;
        let decompressed;
        let module = if name.ends_with(".xz") {
            decompressed = Cmd::new("xz")
                .args(["-dc", "-T1"])
                .stdin(entry.data.clone())
                .output()
                .map_err(|error| Error::invalid(format!("cannot decompress {name}: {error}")))?;
            decompressed.as_slice()
        } else {
            entry.data.as_slice()
        };
        ensure(matches_module_abi(module, abi), || {
            format!("mismatched module ABI: {name}")
        })?;
        if name.contains("/mt7921/") {
            required_firmware.extend(modinfo_values(module, "firmware"));
        }
    }
    Ok(required_firmware)
}

/// The installed system gets a local .deb from 05tillyos-firmware.sh.
/// The driver's unpacked firmware files alone only cover the installer.
fn check_target_firmware_package(
    entries: &BTreeMap<String, Entry>,
    pin: &PackageLock,
) -> Result<()> {
    let expected = format!("firmware/{}", pin.file_name()?);
    let mut candidates = entries.iter().filter(|(path, _)| {
        path.strip_prefix("firmware/firmware-mediatek_")
            .is_some_and(|name| !name.contains('/') && name.ends_with("_all.deb"))
    });
    let Some((path, entry)) = candidates.next() else {
        return Err(Error::invalid(format!(
            "missing target firmware package {expected}"
        )));
    };
    ensure(
        path == &expected && candidates.next().is_none() && entry.is_regular_file(),
        || format!("expected exactly one regular target firmware package {expected}"),
    )?;
    ensure(fsutil::sha256_bytes(&entry.data) == pin.sha256, || {
        format!("target firmware package {expected} SHA256 mismatch")
    })
}

fn check_firmware(entries: &BTreeMap<String, Entry>, required: &BTreeSet<String>) -> Result<()> {
    for firmware in required {
        // The pinned MediaTek package supplies regular files here. A suffix
        // match elsewhere, empty entry or dangling link cannot satisfy a load.
        let name = format!("usr/lib/firmware/{firmware}");
        ensure(
            entries
                .get(&name)
                .is_some_and(|entry| entry.is_regular_file() && !entry.data.is_empty()),
            || format!("driver-declared firmware missing or not populated regular data: {name}"),
        )?;
    }
    Ok(())
}

fn matches_module_abi(module: &[u8], abi: &str) -> bool {
    matches!(
        modinfo_values(module, "vermagic").as_slice(),
        [value] if value.split_ascii_whitespace().next() == Some(abi)
    )
}

/// Values of `key=` entries in a module's NUL-separated .modinfo strings.
fn modinfo_values(module: &[u8], key: &str) -> Vec<String> {
    let prefix = format!("{key}=");
    module
        .split(|&b| b == 0)
        .filter_map(|field| field.strip_prefix(prefix.as_bytes()))
        .filter(|value| !value.is_empty())
        .filter_map(|value| std::str::from_utf8(value).ok().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fdt::Node;

    #[test]
    fn dvd_wireless_uses_the_package_from_the_partition_and_enforces_its_pin() -> Result<()> {
        let fixture = TempDir::new("tillyos-dvd-wpa-test-")?;
        let package = fixture.path().join("package");
        let control = package.join("DEBIAN");
        let sbin = package.join("sbin");
        fs::create_dir_all(&control).at(&control)?;
        fs::create_dir(&sbin).at(&sbin)?;
        write(
            &control.join("control"),
            "Package: wpasupplicant-udeb\nVersion: 1\nArchitecture: arm64\n\
             Maintainer: Test <test@example.invalid>\nDescription: Test udeb\n",
        )?;
        let executable = sbin.join("wpa_supplicant");
        write(&executable, b"fixture")?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).at(&executable)?;

        let disc = fixture.path().join("disc");
        let filename = "pool/main/w/wpa/wpasupplicant-udeb_1_arm64.udeb";
        let udeb = disc.join(filename);
        fs::create_dir_all(disc.join("pool/main/w/wpa")).at(&disc)?;
        Cmd::new("dpkg-deb")
            .arg("--build")
            .arg(&package)
            .arg(&udeb)
            .run()?;
        let digest = sha256_file(&udeb)?;
        let index = disc.join(format!("dists/{}/{DVD_UDEB_INDEX}", crate::dvd::SUITE));
        fs::create_dir_all(
            index
                .parent()
                .ok_or_else(|| Error::invalid("no index parent"))?,
        )
        .at(&index)?;
        Cmd::new("gzip")
            .arg("-c")
            .stdin(format!("Package: wpasupplicant-udeb\nVersion: 1\nFilename: {filename}\nSHA256: {digest}\n").into_bytes())
            .stdout_to(&index)?;
        let iso = fixture.path().join("disc.iso");
        Cmd::new("xorriso")
            .args(["-as", "mkisofs", "-R", "-V", DVD_VOLUME_ID, "-o"])
            .arg(&iso)
            .arg(&disc)
            .run()?;
        let bytes = fsutil::read(&iso)?;
        let mut medium = vec![0; 2048];
        medium.extend_from_slice(&bytes);
        let image = fixture.path().join("disc.img");
        write(&image, &medium)?;
        let part = Partition {
            first: 4,
            last: 3 + bytes.len() as u64 / 512,
            attributes: 0,
            type_guid: BASIC_DATA,
            unique_guid: [0; 16],
        };
        check_package_partition(&image, &part)?;
        let mut short = part.clone();
        short.last = short.first + 67;
        assert!(check_package_partition(&image, &short).is_err());
        short.last -= 1;
        assert!(check_package_partition(&image, &short).is_err());
        let mut pin = PoolFile {
            package: "wpasupplicant-udeb".into(),
            version: "1".into(),
            priority: "standard".into(),
            section: "debian-installer".into(),
            filename: filename.into(),
            size: fs::metadata(&udeb).at(&udeb)?.len(),
            sha256: digest,
        };
        let verified = TempDir::new_in(fixture.path(), "verified-")?;
        check_dvd_wpa_package(&image, &part, &pin, verified.path())?;
        pin.sha256 = "0".repeat(64);
        let rejected = TempDir::new_in(fixture.path(), "rejected-")?;
        let error = check_dvd_wpa_package(&image, &part, &pin, rejected.path())
            .err()
            .ok_or_else(|| Error::invalid("wrong WPA package digest accepted"))?;
        assert!(
            error
                .to_string()
                .contains("differs from the pinned package")
        );
        Ok(())
    }

    #[test]
    fn media_need_the_graphical_and_both_text_frontends() {
        let names = [
            "usr/lib/cdebconf/frontend/gtk.so",
            "usr/lib/tillyos/progress-log.so",
            "usr/lib/cdebconf/frontend/newt.so",
            "usr/lib/cdebconf/frontend/text.so",
            "usr/lib/debian-installer.d/S62Xorg",
            "usr/bin/Xorg",
        ];
        let entry = |mode| Entry {
            mode,
            data: b"x".to_vec(),
        };
        let mut entries: BTreeMap<String, Entry> = names
            .iter()
            .map(|name| ((*name).to_owned(), entry(0o100644)))
            .collect();
        assert!(check_frontends(&entries).is_ok());
        for name in names {
            let original = entries.insert(name.to_owned(), entry(0o120777));
            assert!(check_frontends(&entries).is_err(), "{name} as symlink");
            entries.remove(name);
            assert!(check_frontends(&entries).is_err(), "{name} missing");
            if let Some(original) = original {
                entries.insert(name.to_owned(), original);
            }
        }
    }

    #[test]
    fn overlay_requires_regular_files_even_when_inode_payload_matches() -> Result<()> {
        let dir = TempDir::new("tillyos-overlay-type-")?;
        write(&dir.path().join("policy"), b"contents")?;
        let mut entries = BTreeMap::from([(
            "policy".to_owned(),
            Entry {
                mode: 0o100644,
                data: b"contents".to_vec(),
            },
        )]);
        check_overlay(dir.path(), &entries, Variant::Standard)?;
        entries
            .get_mut("policy")
            .ok_or_else(|| Error::invalid("overlay fixture missing"))?
            .mode = 0o120777;
        assert!(check_overlay(dir.path(), &entries, Variant::Standard).is_err());
        Ok(())
    }

    #[test]
    fn overlay_checks_preseed_against_signed_variant() -> Result<()> {
        let dir = TempDir::new("tillyos-overlay-preseed-")?;
        let source = "d-i anna/choose_modules string partman
";
        write(&dir.path().join("preseed.cfg"), source)?;
        let mut entries = BTreeMap::from([(
            "preseed.cfg".into(),
            Entry {
                mode: 0o100644,
                data: source.as_bytes().to_vec(),
            },
        )]);
        check_overlay(dir.path(), &entries, Variant::Standard)?;
        assert!(check_overlay(dir.path(), &entries, Variant::DebugVol).is_err());
        let entry = entries
            .get_mut("preseed.cfg")
            .ok_or_else(|| Error::invalid("preseed fixture missing"))?;
        entry.data = diagnostic_preseed(source)?.into_bytes();
        check_overlay(dir.path(), &entries, Variant::DebugVol)?;
        assert!(check_overlay(dir.path(), &entries, Variant::Standard).is_err());
        Ok(())
    }

    #[test]
    fn log_filesystem_must_fit_its_partition() -> Result<()> {
        let fixture = TempDir::new("tillyos-fat-test-")?;
        let image = fixture.path().join("logs.fat");
        Cmd::new("mkfs.fat")
            .args(["--invariant", "-F", "32", "-n", LOG_LABEL, "-C"])
            .arg(&image)
            .arg("65536")
            .run()?;
        let mut part = Partition {
            first: 0,
            last: 131071,
            attributes: 0,
            type_guid: BASIC_DATA,
            unique_guid: [0; 16],
        };
        check_log_partition(&image, &part)?;
        part.last -= 1;
        assert!(check_log_partition(&image, &part).is_err());
        Ok(())
    }

    #[test]
    fn fat32_log_label_is_checked() {
        let mut sector = vec![0u8; 512];
        sector[510] = 0x55;
        sector[511] = 0xaa;
        sector[82..90].copy_from_slice(b"FAT32   ");
        sector[71..82].copy_from_slice(b"TILLYOSLOG ");
        assert!(check_fat32_label(&sector).is_ok());
        sector[71..82].copy_from_slice(b"NO NAME    ");
        assert!(check_fat32_label(&sector).is_err());
        sector[71..82].copy_from_slice(b"TILLYOSLOG ");
        sector[82..90].copy_from_slice(b"FAT16   ");
        assert!(check_fat32_label(&sector).is_err());
    }

    #[test]
    fn modinfo_firmware_values_are_found() {
        let module = b"junk\0firmware=mediatek/A.bin\0license=GPL\0firmware=mediatek/B.bin\0";
        assert_eq!(
            modinfo_values(module, "firmware"),
            ["mediatek/A.bin", "mediatek/B.bin"]
        );
    }

    #[test]
    fn module_abi_requires_a_vermagic_field() {
        let abi = "7.3.4+deb13-arm64";
        let vermagic = format!("vermagic={abi} SMP\0");
        assert!(matches_module_abi(vermagic.as_bytes(), abi));
        let description = format!("description=mentions {vermagic}");
        assert!(!matches_module_abi(description.as_bytes(), abi));
        let conflicting = format!("{vermagic}vermagic=6.12 SMP\0");
        assert!(!matches_module_abi(conflicting.as_bytes(), abi));
    }

    #[test]
    fn uncompressed_modules_participate_in_installer_abi_checks() {
        let driver = "usr/lib/modules/test/kernel/mt7921/wifi.ko";
        let mut entries = BTreeMap::from([
            (
                driver.to_owned(),
                Entry {
                    mode: 0o100644,
                    data: b"vermagic=test SMP\0firmware=fixture.bin\0".to_vec(),
                },
            ),
            (
                "usr/lib/firmware/fixture.bin".to_owned(),
                Entry {
                    mode: 0o100644,
                    data: vec![1],
                },
            ),
        ]);
        assert_eq!(check_modules(&entries, "test").ok(), Some(1));
        entries.insert(
            "usr/lib/modules/test/kernel/wrong.ko".to_owned(),
            Entry {
                mode: 0o100644,
                data: b"vermagic=wrong SMP\0".to_vec(),
            },
        );
        assert!(check_modules(&entries, "test").is_err());
    }

    #[test]
    fn module_checks_collect_firmware_across_the_installer_tree() -> Result<()> {
        let mut entries = BTreeMap::new();
        for index in 0..8 {
            let module = format!("usr/lib/modules/test/kernel/mt7921/wifi-{index}.ko");
            let firmware = format!("fixture-{index}.bin");
            entries.insert(
                module,
                Entry {
                    mode: 0o100644,
                    data: format!("vermagic=test SMP\0firmware={firmware}\0").into_bytes(),
                },
            );
            entries.insert(
                format!("usr/lib/firmware/{firmware}"),
                Entry {
                    mode: 0o100644,
                    data: vec![1],
                },
            );
        }
        assert_eq!(check_modules(&entries, "test")?, 8);
        entries.remove("usr/lib/firmware/fixture-7.bin");
        assert!(check_modules(&entries, "test").is_err());
        Ok(())
    }

    #[test]
    fn module_decompression_failure_identifies_the_archive_entry() -> Result<()> {
        let path = "usr/lib/modules/test/kernel/damaged.ko.xz";
        let entries = BTreeMap::from([(
            path.to_owned(),
            Entry {
                mode: 0o100644,
                data: b"not compressed data".to_vec(),
            },
        )]);
        let error = check_modules(&entries, "test")
            .err()
            .ok_or_else(|| Error::invalid("damaged module accepted"))?
            .to_string();
        assert!(error.contains(path), "{error}");
        assert!(error.contains("xz"), "{error}");
        Ok(())
    }

    #[test]
    fn target_firmware_archive_must_be_unique_and_match_the_pin() -> Result<()> {
        let repo = Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        let mut pin = repo.firmware_lock()?;
        let name = format!("firmware/{}", pin.file_name()?);
        let package = Entry {
            mode: 0o100644,
            data: b"pinned package".to_vec(),
        };
        pin.sha256 = fsutil::sha256_bytes(&package.data);
        let mut entries = BTreeMap::new();
        assert!(check_target_firmware_package(&entries, &pin).is_err());
        entries.insert(name.clone(), package.clone());
        check_target_firmware_package(&entries, &pin)?;
        let extra = "firmware/firmware-mediatek_other_all.deb";
        entries.insert(extra.into(), package.clone());
        assert!(check_target_firmware_package(&entries, &pin).is_err());
        entries.remove(extra);
        entries.insert(
            name.clone(),
            Entry {
                mode: 0o120777,
                ..package.clone()
            },
        );
        assert!(check_target_firmware_package(&entries, &pin).is_err());
        entries.insert(
            name,
            Entry {
                data: b"wrong".to_vec(),
                ..package
            },
        );
        assert!(check_target_firmware_package(&entries, &pin).is_err());
        Ok(())
    }

    #[test]
    fn firmware_must_be_populated_regular_data_at_the_kernel_search_path() {
        let name = "usr/lib/firmware/mediatek/WIFI.bin";
        let required = ["mediatek/WIFI.bin".to_owned()].into_iter().collect();
        let good = Entry {
            mode: 0o100644,
            data: b"firmware".to_vec(),
        };
        let mut entries = BTreeMap::from([(name.to_owned(), good.clone())]);
        assert!(check_firmware(&entries, &required).is_ok());
        for bad in [
            Entry {
                data: vec![],
                ..good.clone()
            },
            Entry {
                mode: 0o040755,
                ..good.clone()
            },
            Entry {
                mode: 0o120777,
                data: b"missing.bin".to_vec(),
            },
        ] {
            entries.insert(name.into(), bad);
            assert!(check_firmware(&entries, &required).is_err());
        }
        entries.clear();
        entries.insert(format!("wrong-prefix/{name}"), good);
        assert!(check_firmware(&entries, &required).is_err());
        assert!(check_firmware(&BTreeMap::new(), &required).is_err());
    }

    fn fit_with(algo: &str, value: Vec<u8>) -> Fdt {
        Fdt {
            boot_cpuid: 0,
            reservations: vec![],
            root: Node {
                name: String::new(),
                props: vec![],
                children: vec![Node {
                    name: "images".into(),
                    props: vec![],
                    children: vec![Node {
                        name: "kernel-1".into(),
                        props: vec![("data".into(), b"payload".to_vec())],
                        children: vec![Node {
                            name: "hash-1".into(),
                            props: vec![
                                ("algo".into(), format!("{algo}\0").into_bytes()),
                                ("value".into(), value),
                            ],
                            children: vec![],
                        }],
                    }],
                }],
            },
        }
    }

    #[test]
    fn fit_hashes_are_recomputed_and_unknown_algorithms_fail() -> Result<()> {
        let good = crc32fast::hash(b"payload").to_be_bytes().to_vec();
        assert_eq!(check_fit_hashes(&fit_with("crc32", good))?, 1);
        assert!(check_fit_hashes(&fit_with("crc32", vec![0; 4])).is_err());
        assert!(check_fit_hashes(&fit_with("sha1", vec![0; 20])).is_err());
        Ok(())
    }

    #[test]
    fn every_fit_payload_requires_its_own_hash() -> Result<()> {
        let good = crc32fast::hash(b"payload").to_be_bytes().to_vec();
        let mut fit = fit_with("crc32", good);
        fit.root.children[0].children.push(Node {
            name: "ramdisk-1".into(),
            props: vec![("data".into(), b"unchecked initrd".to_vec())],
            children: vec![],
        });
        assert!(check_fit_hashes(&fit).is_err());
        fit.root.children[0].children.clear();
        assert!(check_fit_hashes(&fit).is_err());
        Ok(())
    }

    #[test]
    fn usrmerge_symlinks_are_required() {
        let link = |target: &str| Entry {
            mode: 0o120777,
            data: target.as_bytes().to_vec(),
        };
        let mut entries: BTreeMap<String, Entry> = ["lib", "bin", "sbin"]
            .iter()
            .map(|n| (n.to_string(), link(&format!("usr/{n}"))))
            .collect();
        assert!(check_usrmerge(&entries).is_ok());
        entries.insert(
            "lib".into(),
            Entry {
                mode: 0o040755,
                data: vec![],
            },
        );
        assert!(check_usrmerge(&entries).is_err());
    }
}
