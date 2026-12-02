//! Installer initrd: Debian's d-i userland with the pinned kernel's udebs.
//!
//! The official initrd is kept member-for-member (device nodes and all)
//! except for the old kernel's module tree and package records. The pinned
//! kernel udebs are unpacked and indexed with Debian's `depmod`, then appended
//! together with the TillyOS overlay.

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result, ensure};
use crate::fsutil::write;
use crate::media::append_cpio;
use crate::newc::{self, Record};
use crate::process::Cmd;

const MODULES: &str = "usr/lib/modules/";
const STATUS: &str = "var/lib/dpkg/status";
const INFO: &str = "var/lib/dpkg/info/";

pub struct Kernel {
    pub vmlinuz: PathBuf,
    /// xz-compressed (CRC32 check) initrd.
    pub initrd: PathBuf,
    /// The kernel package's device trees.
    pub fdtdir: PathBuf,
}

/// Build the initrd for kernel `abi` from Debian's `ramdisk_xz`, the pinned
/// `udebs` and `overlay` (appended last, so it wins).
pub fn assemble(
    ramdisk_xz: &[u8],
    abi: &str,
    udebs: &[PathBuf],
    overlay: &Path,
    work: &Path,
) -> Result<Kernel> {
    let cpio = Cmd::new("xz")
        .args(["-dc", "-T1"])
        .stdin(ramdisk_xz.to_vec())
        .output()?;
    let records = newc::read(&cpio)?;
    let old_abi = installed_abi(&records)?;
    ensure(old_abi != abi, || {
        format!("the Debian initrd already has kernel {abi}")
    })?;

    let stage = work.join("kernel-stage");
    fs::create_dir(&stage).at(&stage)?;
    let mut controls = Vec::new();
    for udeb in udebs {
        Cmd::new("dpkg-deb").arg("-x").arg(udeb).arg(&stage).run()?;
        controls.push(Cmd::new("dpkg-deb").arg("-f").arg(udeb).text()?);
    }
    let modules = stage.join(MODULES).join(abi);
    let vmlinuz = work.join("vmlinuz");
    fs::rename(modules.join("vmlinuz"), &vmlinuz).at(&vmlinuz)?;
    let fdtdir = work.join("dtb");
    fs::rename(modules.join("dtb"), &fdtdir).at(&fdtdir)?;
    // Debian's depmod with the installer's usrmerge layout (lib -> usr/lib).
    let lib = stage.join("lib");
    symlink("usr/lib", &lib).at(&lib)?;
    let indexed = Cmd::new("depmod").arg("-b").arg(&stage).arg(abi).run();
    fs::remove_file(&lib).at(&lib)?;
    indexed?;
    ensure(modules.join("modules.dep").is_file(), || {
        "depmod did not produce modules.dep".into()
    })?;

    let filtered = replace_kernel(records, &old_abi, &controls)?;
    let archive = work.join("initrd.cpio");
    write(&archive, newc::write(&filtered)?)?;
    append_cpio(&stage, &archive)?;
    append_cpio(overlay, &archive)?;
    let initrd = work.join("initrd.xz");
    Cmd::new("xz")
        .args(["-c", "-6", "-T1", "--check=crc32", "--"])
        .arg(&archive)
        .stdout_to(&initrd)?;
    Ok(Kernel {
        vmlinuz,
        initrd,
        fdtdir,
    })
}

/// The single kernel ABI whose module tree the archive contains.
fn installed_abi(records: &[Record]) -> Result<String> {
    let abis: BTreeSet<&str> = records
        .iter()
        .filter_map(|r| r.path().strip_prefix(MODULES))
        .filter_map(|rest| rest.split('/').next())
        .filter(|abi| !abi.is_empty())
        .collect();
    ensure(abis.len() == 1, || {
        format!("expected one kernel module tree in the Debian initrd, found {abis:?}")
    })?;
    abis.into_iter()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| Error::invalid("no kernel module tree in the Debian initrd"))
}

/// Drop the old kernel's modules and package records; replace the old kernel
/// udebs in the status database with `controls` (dpkg-deb -f output).
fn replace_kernel(records: Vec<Record>, old_abi: &str, controls: &[String]) -> Result<Vec<Record>> {
    let old_tree = format!("{MODULES}{old_abi}");
    let old_suffix = format!("-{old_abi}-di");
    let mut status_seen = false;
    let mut out = Vec::new();
    for mut record in records {
        let path = record.path().to_owned();
        if path == old_tree || path.starts_with(&format!("{old_tree}/")) {
            continue;
        }
        if let Some(file) = path.strip_prefix(INFO) {
            let package = file.rsplit_once('.').map_or(file, |(p, _)| p);
            if package.ends_with(&old_suffix) {
                continue;
            }
        }
        if path == STATUS {
            let text = String::from_utf8(record.data)
                .map_err(|_| Error::invalid("installer status database is not UTF-8"))?;
            record.data = rewrite_status(&text, &old_suffix, controls)?.into_bytes();
            status_seen = true;
        }
        out.push(record);
    }
    ensure(status_seen, || "installer status database missing".into())?;
    Ok(out)
}

/// Remove paragraphs of packages named `*<old_suffix>` and add the new ones
/// as installed. Fails if no old kernel package was recorded.
fn rewrite_status(status: &str, old_suffix: &str, controls: &[String]) -> Result<String> {
    let mut removed = 0;
    let mut paragraphs: Vec<String> = Vec::new();
    for paragraph in status
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let name = paragraph
            .lines()
            .find_map(|l| l.strip_prefix("Package: "))
            .unwrap_or("");
        if name.ends_with(old_suffix) {
            removed += 1;
        } else {
            paragraphs.push(paragraph.to_owned());
        }
    }
    ensure(removed > 0, || {
        format!("no packages ending in {old_suffix} in the installer status database")
    })?;
    for control in controls {
        let mut lines = control.trim().lines();
        let first = lines.next().unwrap_or("");
        ensure(first.starts_with("Package: "), || {
            "udeb control does not start with Package".into()
        })?;
        let rest: Vec<&str> = lines.filter(|l| !l.starts_with("Status: ")).collect();
        paragraphs.push(format!(
            "{first}\nStatus: install ok installed\n{}",
            rest.join("\n")
        ));
    }
    Ok(paragraphs.join("\n\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, data: &[u8]) -> Record {
        Record {
            name: name.into(),
            fields: [1, 0o100644, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
            data: data.to_vec(),
        }
    }

    const OLD: &str = "6.12.117+deb13-arm64";
    const STATUS_TEXT: &str = "Package: busybox-udeb\nStatus: install ok installed\nVersion: 1\n\n\
                               Package: mmc-modules-6.12.117+deb13-arm64-di\nStatus: install ok installed\n\
                               Version: 6.12.117-1\n\n\
                               Package: kernel-image-6.12.117+deb13-arm64-di\nStatus: install ok installed\n";

    #[test]
    fn old_kernel_tree_and_records_are_replaced() -> Result<()> {
        let records = vec![
            record("./dev/console", b""),
            record("usr/lib/modules", b""),
            record("usr/lib/modules/6.12.117+deb13-arm64", b""),
            record("usr/lib/modules/6.12.117+deb13-arm64/kernel/x.ko.xz", b"ko"),
            record(
                "var/lib/dpkg/info/mmc-modules-6.12.117+deb13-arm64-di.list",
                b"l",
            ),
            record("var/lib/dpkg/info/busybox-udeb.list", b"l"),
            record(STATUS, STATUS_TEXT.as_bytes()),
        ];
        assert_eq!(installed_abi(&records)?, OLD);
        let control = "Package: mmc-modules-7.3.4+deb13-arm64-di\nVersion: 7.3.4-1\n".to_owned();
        let out = replace_kernel(records, OLD, &[control])?;
        let paths: Vec<&str> = out.iter().map(Record::path).collect();
        assert_eq!(
            paths,
            [
                "dev/console",
                "usr/lib/modules",
                "var/lib/dpkg/info/busybox-udeb.list",
                STATUS
            ]
        );
        let status = String::from_utf8_lossy(&out[3].data).into_owned();
        assert!(status.contains("Package: busybox-udeb"));
        assert!(!status.contains("6.12.117"), "{status}");
        assert!(status.contains(
            "Package: mmc-modules-7.3.4+deb13-arm64-di\nStatus: install ok installed\nVersion: 7.3.4-1"
        ));
        Ok(())
    }

    #[test]
    fn unexpected_initrds_are_rejected() {
        let two = vec![
            record("usr/lib/modules/6.12.117+deb13-arm64/a.ko", b""),
            record("usr/lib/modules/6.1.0-arm64/b.ko", b""),
        ];
        assert!(installed_abi(&two).is_err());
        assert!(installed_abi(&[record("etc/x", b"")]).is_err());
        assert!(
            rewrite_status("Package: busybox-udeb\n", "-6.12.117+deb13-arm64-di", &[]).is_err()
        );
        let no_status = vec![record("usr/lib/modules/6.12.117+deb13-arm64/a.ko", b"")];
        assert!(replace_kernel(no_status, OLD, &[]).is_err());
    }
}
