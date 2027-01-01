//! Inspect the disk produced by an emulated d-i installation without mounting
//! it or attaching any device: e2fsck/debugfs read a regular-file copy.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::FileExt;
use std::path::Path;

use serde::Serialize;

use crate::error::{Error, IoContext, Result, ensure};
use crate::fsutil::{self, TempDir, write};
use crate::gpt;
use crate::kernel;
use crate::policy::{has_installer_diagnostics, missing_params};
use crate::process::Cmd;
use crate::repo::{Repo, to_json};

#[derive(Serialize)]
struct TargetReport<'a> {
    packages: usize,
    kernel: &'a str,
    firmware: &'a str,
    signed_populated_slots: usize,
    personal_accounts: &'a [String],
    physical_boot: &'a str,
    kernel_upgrade_and_rollback: &'a str,
}

/// Files the installer hooks create for the installation alone. Each is
/// removed (or handed to a package) before the installed system first boots.
const INSTALLATION_ONLY: [&str; 5] = [
    "/etc/apt/preferences.d/tillyos-installer-held-back.pref",
    "/etc/apt/preferences.d/tillyos-installer-mesa.pref",
    "/etc/apt/preferences.d/tillyos-kernel-backports",
    "/usr/share/tasksel/descs/debian-tasks.desc.tillyos-original",
    "/usr/share/tasksel/descs/debian-tasks.desc.tillyos",
];

/// Locate the root partition in the current guided layout or its pre-swap form.
pub(crate) fn guided_root(parts: &[gpt::Partition]) -> Result<&gpt::Partition> {
    match parts {
        [first, second, root, tail @ ..]
            if first.is_chromeos_kernel()
                && second.is_chromeos_kernel()
                && !root.is_chromeos_kernel()
                && !root.is_linux_swap()
                && (tail.is_empty() || matches!(tail, [swap] if swap.is_linux_swap())) =>
        {
            Ok(root)
        }
        _ => Err(Error::invalid(
            "expected two ChromeOS kernel slots, a root partition and optional trailing swap",
        )),
    }
}

/// `test_dir` is a `tillyos test install` directory holding `target.img`
/// and `expected-password-hash`.
pub fn inspect(repo: &Repo, test_dir: &Path, reports: &Path) -> Result<()> {
    let image = test_dir.join("target.img");
    ensure(fs::metadata(&image).at(&image)?.is_file(), || {
        "expected the owned regular-file virtual target".into()
    })?;
    let parts = gpt::read_contiguous(&image)?;
    let root_part = guided_root(&parts)?;
    ensure(parts.len() == 4, || {
        "expected a swap partition on the freshly installed target".into()
    })?;
    fs::create_dir_all(reports).at(reports)?;
    let work = TempDir::new("tillyos-target-")?;
    let root = work.path().join("root.ext4");
    fsutil::copy_sectors(&image, root_part.first, root_part.sectors(), &root)?;
    Cmd::new("e2fsck").arg("-fn").arg(&root).run()?;
    let read = |path: &str| -> Result<String> {
        let data = Cmd::new("debugfs")
            .arg("-R")
            .arg(format!("cat {path}"))
            .arg(&root)
            .output()?;
        ensure(!data.is_empty(), || {
            format!("missing or empty target file {path}")
        })?;
        String::from_utf8(data).map_err(|_| Error::invalid(format!("{path} is not UTF-8")))
    };

    let exists = |path: &str| -> Result<bool> {
        let stat = Cmd::new("debugfs")
            .arg("-R")
            .arg(format!("stat {path}"))
            .arg(&root)
            .text()?;
        Ok(stat.lines().any(|line| line.starts_with("Inode:")))
    };
    // The unmounted-target cleanup went unnoticed in 0.5.0 and 1.0.0 because
    // nothing looked for what the installer must not leave behind.
    ensure(exists("/etc/apt/sources.list")?, || {
        "cannot read the target's /etc/apt/sources.list".into()
    })?;
    let leftovers: Vec<&str> = INSTALLATION_ONLY
        .iter()
        .copied()
        .filter_map(|path| exists(path).map(|found| found.then_some(path)).transpose())
        .collect::<Result<_>>()?;
    ensure(leftovers.is_empty(), || {
        format!(
            "the installer left installation-only files on the target: {}",
            leftovers.join(", ")
        )
    })?;
    if let Ok(vscode) = read("/etc/apt/sources.list.d/vscode.sources") {
        ensure(
            !vscode.starts_with("# Added by the TillyOS installer"),
            || "the installer left its Visual Studio Code placeholder source".into(),
        )?;
    }

    let personal = check_accounts(&read("/etc/passwd")?, &read("/etc/shadow")?, test_dir)?;
    let overlay = repo.overlay();
    let target_cmdline = read("/etc/kernel/cmdline")?;
    for (target, source) in [
        (
            "/etc/udev/rules.d/99-magneton-function-keys.rules",
            "etc/udev/rules.d/99-magneton-function-keys.rules",
        ),
        (
            "/etc/apt/preferences.d/tillyos-mesa-backports.pref",
            "usr/share/tillyos/mesa-backports.pref",
        ),
        (
            "/usr/share/alsa/ucm2/MediaTek/mt8186-sof/mt6366-rt1019-rt5682s/HiFi.conf",
            "usr/share/tillyos/ucm2/MediaTek/mt8186-sof/mt6366-rt1019-rt5682s/HiFi.conf",
        ),
        (
            "/usr/share/alsa/ucm2/MediaTek/mt8186-sof/mt6366-rt1019-rt5682s/sof-mt8186-mt6366-rt1019-rt5682s.conf",
            "usr/share/tillyos/ucm2/MediaTek/mt8186-sof/mt6366-rt1019-rt5682s/sof-mt8186-mt6366-rt1019-rt5682s.conf",
        ),
        (
            "/usr/local/share/applications/org.gnome.Snapshot.desktop",
            "usr/share/tillyos/desktop/usr/local/share/applications/org.gnome.Snapshot.desktop",
        ),
        (
            "/etc/depthcharge-tools/config.d/tillyos-steelix",
            "usr/share/tillyos/depthcharge-tools-steelix.conf",
        ),
    ] {
        ensure(
            read(target)? == fsutil::read_text(&overlay.join(source))?,
            || format!("target {target} differs from the TillyOS policy file"),
        )?;
    }
    // tillyos-basesystem's hardware policy files, at their installed paths.
    let basesystem = repo.basesystem();
    for relative in fsutil::walk(&basesystem)? {
        let source = basesystem.join(&relative);
        if !fs::symlink_metadata(&source).at(&source)?.is_file() {
            continue;
        }
        let target = format!("/{}", relative.display());
        ensure(read(&target)? == fsutil::read_text(&source)?, || {
            format!("target {target} differs from the tillyos-basesystem file")
        })?;
    }
    ensure(
        target_cmdline
            == fsutil::read_text(&overlay.join("usr/share/tillyos/target-kernel-cmdline"))?,
        || "target /etc/kernel/cmdline differs from the TillyOS policy file".into(),
    )?;
    let target_params: Vec<_> = target_cmdline.split_whitespace().collect();

    let packages = installed_packages(&read("/var/lib/dpkg/status")?);
    ensure(packages.contains_key("unattended-upgrades"), || {
        "target is missing unattended-upgrades".into()
    })?;
    let auto_upgrades = read("/etc/apt/apt.conf.d/20auto-upgrades")?;
    ensure(
        auto_upgrades
            .lines()
            .any(|line| line.trim() == "APT::Periodic::Unattended-Upgrade \"1\";"),
        || "automatic security updates are disabled on the target".into(),
    )?;
    ensure(packages.contains_key("systemd-zram-generator"), || {
        "target is missing the generator for compressed RAM swap".into()
    })?;
    ensure(packages.contains_key("systemd-oomd"), || {
        "target is missing systemd-oomd, which ends runaway memory use".into()
    })?;
    ensure(packages.contains_key("alsa-ucm-conf"), || {
        "target is missing the shared ALSA UCM configuration package".into()
    })?;
    for path in [
        "/usr/share/alsa/ucm2/lib/card-init.conf",
        "/usr/share/alsa/ucm2/lib/ctl-remap.conf",
    ] {
        read(path)?;
    }
    for (target, source) in [
        (
            "/usr/lib/systemd/system/depthcharge-tools.service.d/20-tillyos-magneton-keyboard.conf",
            "kernel/20-tillyos-magneton-keyboard.conf",
        ),
        (
            "/usr/lib/tillyos/magneton-keyboard-ready.sh",
            "kernel/magneton-keyboard-ready.sh",
        ),
        (
            "/usr/share/kernel/postinst.d/50-tillyos-magneton-dtb",
            "kernel/magneton-dtb-postinst",
        ),
        (
            "/usr/share/kernel/postrm.d/50-tillyos-magneton-dtb",
            "kernel/magneton-dtb-postrm",
        ),
        (
            "/usr/lib/udev/rules.d/60-tillyos-magneton-thermal.rules",
            "kernel/60-tillyos-magneton-thermal.rules",
        ),
        (
            "/usr/lib/udev/rules.d/61-tillyos-magneton-charge-limit.rules",
            "kernel/61-tillyos-magneton-charge-limit.rules",
        ),
        (
            "/usr/lib/systemd/system/tillyos-magneton-dtb.service",
            "kernel/tillyos-magneton-dtb.service",
        ),
    ] {
        ensure(
            read(target)? == fsutil::read_text(&repo.root.join(source))?,
            || format!("target {target} differs from {source} in tillyos-kernel-magneton"),
        )?;
    }
    ensure(
        read("/etc/apt/preferences.d/00-tillyos-magneton-kernel.pref")?
            == fsutil::read_text(&repo.root.join("kernel/00-tillyos-magneton-kernel.pref"))?
            && [
                "linux-base-arm64",
                "linux-image-arm64",
                "linux-modules-arm64",
                "linux-headers-arm64",
            ]
            .iter()
            .all(|name| !packages.contains_key(*name)),
        || "target is not using the TillyOS kernel upgrade policy".into(),
    )?;
    let sources = read("/etc/apt/sources.list.d/tillyos-kernel-backports.sources")?;
    ensure(
        sources
            .lines()
            .any(|line| line == "Suites: trixie-backports"),
        || "target backports source is missing the required suite".into(),
    )?;
    let firmware = repo.firmware_lock()?;
    ensure(
        packages.get("firmware-mediatek").map(String::as_str) == Some(firmware.version.as_str()),
        || "pinned firmware-mediatek was not installed".into(),
    )?;
    // Every TillyOS package is installed by default, with no opt-out.
    let (tillyos_names, tillyos_version) = crate::packages::expected(repo)?;
    for name in &tillyos_names {
        ensure(packages.get(name) == Some(&tillyos_version), || {
            format!("TillyOS package {name} {tillyos_version} was not installed")
        })?;
    }
    // The standard installation: both desktops with both login screens, GDM
    // the default, the game pack, and Software Centre for everything optional.
    for name in [
        "task-gnome-desktop",
        "task-xfce-desktop",
        "gdm3",
        "lightdm",
        "tillyos-apps-common",
        "tillyos-games",
    ] {
        ensure(packages.contains_key(name), || {
            format!("{name} was not installed; every installation includes it")
        })?;
    }
    ensure(
        read("/etc/X11/default-display-manager")?.trim() == "/usr/sbin/gdm3",
        || "GDM is not the default display manager".into(),
    )?;
    let optional: Vec<&str> = packages
        .keys()
        .map(String::as_str)
        .filter(|name| {
            (name.starts_with("tillyos-apps-") && *name != "tillyos-apps-common")
                || name.starts_with("tillyos-repo-")
        })
        .collect();
    ensure(optional.is_empty(), || {
        format!("the installer added optional software: {optional:?}")
    })?;
    // ShellMate comes from the medium and loads through Debian's diverted
    // /etc/bash.bashrc.
    ensure(packages.contains_key("shellmate"), || {
        "shellmate was not installed".into()
    })?;
    ensure(
        read("/var/lib/dpkg/diversions")?
            .contains("/etc/bash.bashrc\n/etc/bash.bashrc.distrib\nshellmate\n"),
        || "shellmate does not divert /etc/bash.bashrc".into(),
    )?;
    ensure(
        packages.contains_key("depthcharge-tools") && !packages.contains_key("velvet-tools"),
        || "target boot tools differ from Debian policy".into(),
    )?;
    let kernels: Vec<&str> = packages
        .keys()
        .filter_map(|name| name.strip_prefix("linux-image-"))
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    ensure(kernels.len() == 1, || {
        format!("expected one initial Debian kernel package, found {kernels:?}")
    })?;
    let release = kernels[0];
    let kernel_lock = repo.kernel_lock()?;
    check_kernel_abi(release, &kernel_lock.abi)?;
    for package in ["dkms".to_owned(), format!("linux-headers-{release}")] {
        ensure(packages.contains_key(&package), || {
            format!("{package} is not installed; the TillyOS DKMS kernel fixes cannot build")
        })?;
    }
    let dkms_dir = format!("/lib/modules/{release}/updates/dkms");
    let listing = Cmd::new("debugfs")
        .arg("-R")
        .arg(format!("ls -p {dkms_dir}"))
        .arg(&root)
        .text()?;
    let missing = missing_modules(&listing, &dkms_modules(&overlay)?);
    ensure(missing.is_empty(), || {
        format!("DKMS did not install {} in {dkms_dir}", missing.join(", "))
    })?;
    let tmp_mount = Cmd::new("debugfs")
        .arg("-R")
        .arg("stat /etc/systemd/system/tmp.mount")
        .arg(&root)
        .text()?;
    ensure(is_masked(&tmp_mount), || {
        "tmp.mount is not masked; /tmp would be a tmpfs in RAM".into()
    })?;
    for hook in [
        "/etc/initramfs/post-update.d/depthcharge-tools",
        "/etc/kernel/postinst.d/zz-depthcharge-tools",
    ] {
        ensure(read(hook)?.contains("depthchargectl write"), || {
            format!("Debian kernel update hook missing: {hook}")
        })?;
    }

    let fs_uuid = Cmd::new("blkid")
        .args(["-p", "-s", "UUID", "-o", "value"])
        .arg(&root)
        .text()?
        .trim()
        .to_owned();
    let fstab = read("/etc/fstab")?;
    ensure(fstab_mounts_root(&fstab, &fs_uuid), || {
        "fstab does not identify the new root UUID".into()
    })?;
    let swap = Cmd::new("blkid")
        .args(["-p", "-o", "export", "-O"])
        .arg((parts[3].first * 512).to_string())
        .arg("-S")
        .arg((parts[3].sectors() * 512).to_string())
        .arg(&image)
        .text()?;
    let swap_uuid = swap_uuid(&swap)?;
    ensure(fstab_mounts_swap(&fstab, &swap_uuid), || {
        format!("fstab does not enable the swap partition {swap_uuid}")
    })?;
    let root_ids = [
        format!("root=uuid={fs_uuid}"),
        format!("root=partuuid={}", parts[2].partuuid()),
    ];
    let mut populated = 0;
    let disk = fs::File::open(&image).at(&image)?;
    for (index, slot) in parts[..2].iter().enumerate() {
        let mut magic = [0; 8];
        disk.read_exact_at(&mut magic, slot.first * 512)
            .at(&image)?;
        if magic == [0; 8] {
            continue; // d-i writes one slot; the first update fills the other.
        }
        let packed = work.path().join(format!("kernel-{}", index + 1));
        fsutil::copy_sectors(&image, slot.first, slot.sectors(), &packed)?;
        let report = kernel::inspect(&packed, &reports.join(format!("kernel-{}", index + 1)))?;
        let lower = report.cmdline.to_lowercase();
        ensure(
            lower
                .split_whitespace()
                .any(|w| root_ids.iter().any(|id| id == w)),
            || {
                format!(
                    "slot {} root identity differs: {}",
                    index + 1,
                    report.cmdline
                )
            },
        )?;
        let missing = missing_params(&report.cmdline, &target_params);
        ensure(missing.is_empty(), || {
            format!(
                "slot {} lacks {}: {}",
                index + 1,
                missing.join(" "),
                report.cmdline
            )
        })?;
        ensure(!has_installer_diagnostics(&report.cmdline), || {
            format!(
                "slot {} inherited installer diagnostic parameters",
                index + 1
            )
        })?;
        ensure(
            slot.priority() > 0 && (slot.tries() > 0 || slot.successful()),
            || format!("written slot {} is not bootable", index + 1),
        )?;
        populated += 1;
    }
    ensure(populated > 0, || "no signed target boot image".into())?;

    let mut listing = String::new();
    for (name, version) in &packages {
        listing.push_str(name);
        listing.push('\t');
        listing.push_str(version);
        listing.push('\n');
    }
    write(&reports.join("packages.tsv"), listing)?;
    let result = TargetReport {
        packages: packages.len(),
        kernel: release,
        firmware: &firmware.version,
        signed_populated_slots: populated,
        personal_accounts: &personal,
        physical_boot: "NOT RUN",
        kernel_upgrade_and_rollback: "see `tillyos test kernel-update`",
    };
    write(&reports.join("result.json"), to_json(&result)?)?;
    Ok(())
}

/// Every `BUILT_MODULE_NAME[n]` of the DKMS trees the installer registers.
fn dkms_modules(overlay: &Path) -> Result<Vec<String>> {
    let trees = overlay.join("usr/share/tillyos/dkms");
    let mut modules = Vec::new();
    for entry in fs::read_dir(&trees).at(&trees)? {
        let conf = entry.at(&trees)?.path().join("dkms.conf");
        let before = modules.len();
        for line in fsutil::read_text(&conf)?.lines() {
            let built = line
                .split_once('=')
                .filter(|(key, _)| key.starts_with("BUILT_MODULE_NAME["));
            if let Some((_, value)) = built {
                let name = value.trim().trim_matches('"');
                ensure(!name.is_empty(), || {
                    format!("empty module name in {}", conf.display())
                })?;
                modules.push(name.to_owned());
            }
        }
        ensure(modules.len() > before, || {
            format!("{} names no module", conf.display())
        })?;
    }
    ensure(!modules.is_empty(), || {
        "no DKMS trees in the overlay".into()
    })?;
    modules.sort();
    Ok(modules)
}

/// Whether `debugfs stat` describes a unit masked as `systemctl mask` does:
/// a symlink to /dev/null.
fn is_masked(stat: &str) -> bool {
    stat.lines()
        .any(|line| line.starts_with("Inode:") && line.contains("Type: symlink"))
        && stat
            .lines()
            .any(|line| line.trim() == "Fast link dest: \"/dev/null\"")
}

/// The UUID of a swap area from `blkid -p -o export` output.
fn swap_uuid(export: &str) -> Result<String> {
    let field = |key: &str| {
        export
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .map(str::trim)
    };
    ensure(field("TYPE=") == Some("swap"), || {
        "the fourth target partition holds no swap area".into()
    })?;
    match field("UUID=") {
        Some(uuid) if !uuid.is_empty() => Ok(uuid.to_lowercase()),
        _ => Err(Error::invalid("the target swap area has no UUID")),
    }
}

/// Mount point and filesystem type for automatic entries matching this UUID.
fn fstab_entries<'a>(fstab: &'a str, uuid: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    fstab.lines().filter_map(move |line| {
        let mut fields = line.split_whitespace().take_while(|s| !s.starts_with('#'));
        let source = fields.next()?;
        let id = source
            .strip_prefix("UUID=")
            .or_else(|| source.strip_prefix("/dev/disk/by-uuid/"))?;
        if id.is_empty() || !id.eq_ignore_ascii_case(uuid) {
            return None;
        }
        let mount = fields.next()?;
        let kind = fields.next()?;
        let options = fields.next()?;
        (!options.split(',').any(|option| option == "noauto")).then_some((mount, kind))
    })
}

fn fstab_mounts_root(fstab: &str, uuid: &str) -> bool {
    fstab_entries(fstab, uuid).any(|(mount, kind)| mount == "/" && kind != "swap")
}

fn fstab_mounts_swap(fstab: &str, uuid: &str) -> bool {
    fstab_entries(fstab, uuid).any(|(_, kind)| kind == "swap")
}

/// Modules absent from a `debugfs ls -p` listing (`/inode/mode/uid/gid/name/size/`),
/// accepting the compressed forms Debian's DKMS installs.
fn missing_modules(listing: &str, modules: &[String]) -> Vec<String> {
    let names: Vec<&str> = listing
        .lines()
        .filter_map(|line| line.split('/').nth(5))
        .collect();
    modules
        .iter()
        .filter(|module| {
            !["ko", "ko.xz", "ko.zst", "ko.gz"]
                .iter()
                .any(|ext| names.contains(&format!("{module}.{ext}").as_str()))
        })
        .cloned()
        .collect()
}

fn check_kernel_abi(release: &str, expected: &str) -> Result<()> {
    ensure(release == expected, || {
        format!("target kernel {release} differs from pinned ABI {expected}")
    })
}

/// Exactly the requested personal account, with the requested password hash,
/// a locked root and no legacy default account.
fn check_accounts(passwd: &str, shadow: &str, test_dir: &Path) -> Result<Vec<String>> {
    let mut personal = Vec::new();
    for line in passwd.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        ensure(fields.len() >= 3, || {
            format!("malformed passwd line: {line}")
        })?;
        ensure(fields[0] != "linux", || {
            "legacy default account present".into()
        })?;
        let uid: u32 = fields[2]
            .parse()
            .map_err(|_| Error::invalid(format!("bad uid in passwd: {line}")))?;
        if (1000..60000).contains(&uid) {
            personal.push(fields[0].to_owned());
        }
    }
    ensure(personal == ["vmtest"], || {
        format!("unexpected personal accounts {personal:?}")
    })?;
    let hashes: BTreeMap<&str, &str> = shadow
        .lines()
        .filter_map(|l| {
            let mut f = l.split(':');
            Some((f.next()?, f.next()?))
        })
        .collect();
    let expected = fsutil::read_text(&test_dir.join("expected-password-hash"))?;
    ensure(hashes.get("vmtest") == Some(&expected.trim()), || {
        "d-i did not install the requested password".into()
    })?;
    ensure(
        hashes
            .get("root")
            .is_some_and(|h| h.starts_with('!') || h.starts_with('*')),
        || "root account is not locked".into(),
    )?;
    Ok(personal)
}

/// Installed package name -> version from a dpkg status file.
pub(crate) fn installed_packages(status: &str) -> BTreeMap<String, String> {
    status
        .split("\n\n")
        .filter_map(|paragraph| {
            let field = |key: &str| {
                paragraph
                    .lines()
                    .find_map(|l| l.strip_prefix(key)?.strip_prefix(": "))
            };
            // The selection (for example hold) is independent of the current state.
            let mut status = field("Status")?.split_ascii_whitespace();
            status.next()?;
            if status.next() != Some("ok")
                || status.next() != Some("installed")
                || status.next().is_some()
            {
                return None;
            }
            Some((field("Package")?.to_owned(), field("Version")?.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guided_root_is_the_third_partition_with_or_without_swap() -> Result<()> {
        let partition = |first, type_guid| gpt::Partition {
            first,
            last: first + 15,
            attributes: 0,
            type_guid,
            unique_guid: [0; 16],
        };
        let mut parts = [
            partition(64, gpt::CHROMEOS_KERNEL),
            partition(80, gpt::CHROMEOS_KERNEL),
            partition(96, [1; 16]),
            partition(112, gpt::LINUX_SWAP),
        ];
        assert_eq!(guided_root(&parts)?, &parts[2]);
        assert_eq!(guided_root(&parts[..3])?, &parts[2]);
        assert!(guided_root(&parts[..2]).is_err());
        parts.swap(2, 3);
        assert!(guided_root(&parts).is_err());
        parts.swap(2, 3);
        parts.swap(0, 2);
        assert!(guided_root(&parts).is_err());
        Ok(())
    }

    #[test]
    fn initial_kernel_must_match_the_installer_pin() -> Result<()> {
        check_kernel_abi("7.3.4+deb13-arm64", "7.3.4+deb13-arm64")?;
        assert!(check_kernel_abi("6.12.117+deb13-arm64", "7.3.4+deb13-arm64").is_err());
        Ok(())
    }

    #[test]
    fn dkms_modules_come_from_the_overlay_trees() -> Result<()> {
        let repo = Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        assert_eq!(
            dkms_modules(&repo.overlay())?,
            [
                "cros_charge-control",
                "ite-it6505",
                "mtk-svs",
                "snd-soc-mtk-common",
                "snd-sof"
            ]
        );
        let dir = TempDir::new("tillyos-dkms-conf-")?;
        let tree = dir.path().join("usr/share/tillyos/dkms/x-1");
        fs::create_dir_all(&tree).at(&tree)?;
        for bad in ["PACKAGE_NAME=\"x\"\n", "BUILT_MODULE_NAME[0]=\"\"\n"] {
            write(&tree.join("dkms.conf"), bad)?;
            assert!(dkms_modules(dir.path()).is_err(), "{bad}");
        }
        // A tree that names no module fails even beside good trees, whatever
        // order the directory lists them in.
        for (name, conf) in [
            ("a-1", "BUILT_MODULE_NAME[0]=\"a\"\n"),
            ("x-1", "PACKAGE_NAME=\"x\"\n"),
            ("z-1", "BUILT_MODULE_NAME[0]=\"z\"\n"),
        ] {
            let tree = dir.path().join("usr/share/tillyos/dkms").join(name);
            fs::create_dir_all(&tree).at(&tree)?;
            write(&tree.join("dkms.conf"), conf)?;
        }
        assert!(dkms_modules(dir.path()).is_err());
        Ok(())
    }

    #[test]
    fn tmp_mount_must_be_a_dev_null_symlink() {
        let masked = "Inode: 3803074   Type: symlink    Mode:  0777   Flags: 0x0\n\
                      Links: 1   Blockcount: 0\n\
                      Fast link dest: \"/dev/null\"\n";
        assert!(is_masked(masked));
        for bad in [
            "",
            "/etc/systemd/system/tmp.mount: File not found by ext2_lookup\n",
            "Inode: 12   Type: regular    Mode:  0644   Flags: 0x80000\n",
            "Inode: 12   Type: regular    Mode:  0644\nFast link dest: \"/dev/null\"\n",
            "Inode: 12   Type: symlink    Mode:  0777   Flags: 0x0\n\
             Fast link dest: \"/usr/lib/systemd/system/tmp.mount\"\n",
        ] {
            assert!(!is_masked(bad), "{bad}");
        }
    }

    #[test]
    fn swap_must_be_a_uuid_swap_area_enabled_in_fstab() -> Result<()> {
        let export = "DEVNAME=target.img\nUUID=49F9B58F-153C-4689-A755-009F507BB755\nTYPE=swap\n";
        let uuid = swap_uuid(export)?;
        assert_eq!(uuid, "49f9b58f-153c-4689-a755-009f507bb755");
        assert!(swap_uuid("UUID=x\nTYPE=ext4\n").is_err());
        assert!(swap_uuid("TYPE=swap\n").is_err());
        assert!(swap_uuid("TYPE=swap\nUUID=\n").is_err());

        let fstab = "# swap was on /dev/vdb4 during installation\n\
                     UUID=49F9B58F-153C-4689-A755-009F507BB755 none swap sw 0 0\n";
        assert!(fstab_mounts_swap(fstab, &uuid));
        for bad in [
            "",
            "#UUID=49f9b58f-153c-4689-a755-009f507bb755 none swap sw 0 0\n",
            "UUID=49f9b58f-153c-4689-a755-009f507bb755 / ext4 defaults 0 1\n",
            "UUID=00000000-153c-4689-a755-009f507bb755 none swap sw 0 0\n",
            "/dev/vdb4 none swap sw 0 0\n",
        ] {
            assert!(!fstab_mounts_swap(bad, &uuid), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn root_uuid_must_identify_the_active_root_entry() {
        assert!(fstab_mounts_root(
            "/dev/disk/by-uuid/abcd / ext4 defaults",
            "abcd"
        ));
        assert!(fstab_mounts_root("UUID=ABCD\t/ ext4 defaults 0 1", "abcd"));
        for bad in [
            "# UUID=abcd / ext4 defaults",
            "UUID=other / ext4 defaults # abcd",
            "UUID=abcd /home ext4 defaults",
            "UUID=abcd1 / ext4 defaults",
            "UUID=abcd / swap sw",
            "UUID=abcd / ext4 # defaults",
        ] {
            assert!(!fstab_mounts_root(bad, "abcd"), "{bad}");
        }
        assert!(!fstab_mounts_swap("UUID=abcd none swap sw,noauto", "abcd"));
    }

    #[test]
    fn dkms_listing_must_hold_every_module() {
        let required = ["ite-it6505".to_owned(), "snd-soc-mtk-common".to_owned()];
        let listing = "/2/40755/0/0/./4096/\n/12/100644/0/0/ite-it6505.ko.xz/44148/\n\
                       /13/100644/0/0/snd-soc-mtk-common.ko.xz/18000/\n";
        assert!(missing_modules(listing, &required).is_empty());
        let partial = "/12/100644/0/0/ite-it6505.ko.xz/44148/\n\
                       /14/100644/0/0/snd-soc-mtk-common.ko.xz.bak/1/\n";
        assert_eq!(missing_modules(partial, &required), ["snd-soc-mtk-common"]);
        assert_eq!(missing_modules("", &required), required);
    }

    #[test]
    fn only_installed_packages_are_listed() {
        let status = "Package: a\nStatus: install ok installed\nVersion: 1\n\n\
                      Package: b\nStatus: deinstall ok config-files\nVersion: 2\n\n\
                      Package: c\nStatus: hold ok installed\nVersion: 3\n\n\
                      Package: d\nStatus: deinstall ok installed\nVersion: 4\n\n\
                      Package: e\nStatus: install reinstreq installed\nVersion: 5\n";
        let packages = installed_packages(status);
        assert_eq!(packages.len(), 3);
        assert_eq!(packages.get("a").map(String::as_str), Some("1"));
        assert_eq!(packages.get("c").map(String::as_str), Some("3"));
        assert_eq!(packages.get("d").map(String::as_str), Some("4"));
    }

    #[test]
    fn accounts_require_exactly_the_requested_user() -> Result<()> {
        let dir = TempDir::new("tillyos-accounts-")?;
        write(&dir.path().join("expected-password-hash"), "$6$hash\n")?;
        let passwd = "root:x:0:0::/root:/bin/bash\nvmtest:x:1000:1000::/home/vmtest:/bin/bash\n";
        let shadow = "root:!:1::::::\nvmtest:$6$hash:1::::::\n";
        assert_eq!(check_accounts(passwd, shadow, dir.path())?, ["vmtest"]);
        let extra = format!("{passwd}linux:x:1001:1001::/home/linux:/bin/bash\n");
        assert!(check_accounts(&extra, shadow, dir.path()).is_err());
        assert!(
            check_accounts(
                passwd,
                "root:$6$x:1::::::\nvmtest:$6$hash:1::::::\n",
                dir.path()
            )
            .is_err()
        );
        assert!(
            check_accounts(
                passwd,
                "root:!:1::::::\nvmtest:$6$other:1::::::\n",
                dir.path()
            )
            .is_err()
        );
        Ok(())
    }
}
