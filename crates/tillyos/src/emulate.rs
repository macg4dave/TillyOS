//! Emulated installation tests on QEMU's generic `virt` machine.
//!
//! Only newly created regular files are attached to QEMU. These tests do not
//! emulate Depthcharge or Magneton hardware; see TESTING.md for what they prove.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;

use crate::error::{Error, IoContext, Result, ensure};
use crate::fsutil::{self, hex, sha256_file, write};
use crate::gpt;
use crate::kernel;
use crate::newc;
use crate::policy::{IMAGE_NAME, Variant};
use crate::process::Cmd;
use crate::target::{guided_root, installed_packages};

const GUEST_DOMAIN: &str = "test.invalid";
/// Local default. Hosted CI sets a shorter guest deadline to leave time for
/// collecting failure diagnostics and running the installed-kernel checks.
const INSTALL_TIMEOUT_SECONDS: u64 = 21_600;
const UPDATE_TIMEOUT: &str = "2400";
const TARGET_BYTES: u64 = 24 * 1024 * 1024 * 1024;
/// The installation and update tests' disks are throwaway copies, so QEMU
/// may ignore the guest's flush requests (cache=unsafe, as the Debian
/// Installer wiki's QEMU page uses): dpkg flushes after every package it
/// unpacks, and each flush otherwise waits on the runner's disk. QEMU still
/// writes everything out when it exits normally, before the disk is
/// inspected; a killed run fails the test anyway.
const SCRATCH_DRIVE: &str = "if=virtio,cache=unsafe";
const PROGRESS_PREFIX: &str = "TILLYOS-PROGRESS ";
const ACCEPT_HOSTNAME_HOOK: &str = "/usr/lib/tillyos/test-accept-hostname.sh";
// Accept the current suggestion after the medium's early command, as a user
// would. Never supply a hostname in the test preseed.
const ACCEPT_HOSTNAME: &[u8] = b"#!/bin/sh\n\
    set -e\n\
    . /usr/share/debconf/confmodule\n\
    db_fset netcfg/get_hostname seen true\n";
const PROGRESS_HOOK: &str = "usr/lib/debian-installer-startup.d/S13tillyos-test-progress";
/// What TillyOS hooks log when they carry on without finishing their work.
/// None of these may happen in the emulated installation; each must still
/// be logged by some hook (`degraded_messages_are_still_logged`).
const DEGRADED: [&str; 3] = [
    "Unexpected Xfce default panel layout",
    "Cannot queue",
    "Could not restore Debian's task list",
];
/// What every installation gets without a question: both desktops with
/// their login screens, the SSH server, ShellMate and the game pack.
const STANDARD_INSTALLATION: [&str; 10] = [
    "tasksel",
    "task-desktop",
    "task-gnome-desktop",
    "task-xfce-desktop",
    "task-ssh-server",
    "gdm3",
    "lightdm",
    "shellmate",
    "tillyos-games",
    "tillyos-apps-common",
];
/// Written by apt-cdrom-setup's finish-install.d/10apt-cdrom-setup when the
/// medium is not a real CD.
const CDROM_DISABLED_NOTE: &str = "# The matching \"deb cdrom\" entries were disabled at the end";

/// Private files extracted from a signed kernel slot of the image under test.
pub(crate) struct InstallerBoot {
    files: fsutil::TempDir,
    pub signed: String,
    pub kernel_guid: String,
}

impl InstallerBoot {
    pub(crate) fn read(image: &Path) -> Result<Self> {
        ensure(fs::metadata(image).at(image)?.is_file(), || {
            "expected a regular installer image".into()
        })?;
        let parts = gpt::read_contiguous(image)?;
        let slot = parts
            .first()
            .filter(|part| part.is_chromeos_kernel())
            .ok_or_else(|| Error::invalid("installer image has no first ChromeOS kernel slot"))?;
        Self::from_slot(image, slot)
    }

    /// The kernel, initrd and command line that the firmware loads from `slot`.
    fn from_slot(image: &Path, slot: &gpt::Partition) -> Result<Self> {
        let files = fsutil::TempDir::new("tillyos-installer-boot-")?;
        let packed = files.path().join("packed");
        fsutil::copy_sectors(image, slot.first, slot.sectors(), &packed)?;
        let kernel = kernel::inspect(&packed, files.path())?;
        fs::remove_file(&packed).at(&packed)?;
        let compression = kernel
            .fit
            .require("/images/kernel-1")?
            .prop_str("compression");
        ensure(matches!(compression, None | Some("none")), || {
            format!("QEMU cannot boot a {compression:?} compressed slot kernel")
        })?;
        write(
            &files.path().join("linux"),
            kernel.fit.require_prop("/images/kernel-1", "data")?,
        )?;
        write(
            &files.path().join("initrd"),
            kernel.fit.require_prop("/images/ramdisk-1", "data")?,
        )?;
        Ok(Self {
            files,
            signed: kernel.cmdline,
            kernel_guid: slot.partuuid(),
        })
    }

    /// Append the medium's preseed.cfg with `answers` added, as the last
    /// archive of the initrd. The medium itself is not changed.
    pub(crate) fn add_answers(&self, answers: &str) -> Result<()> {
        let path = self.files.path().join("initrd");
        let mut initrd = fs::read(&path).at(&path)?;
        let cpio = Cmd::new("xz")
            .args(["-dc", "-T1"])
            .stdin(initrd.clone())
            .output()?;
        let archive = answers_archive(&cpio, answers)?;
        // The kernel unpacks concatenated archives and skips the zeros
        // between them; an uncompressed one must start 4-byte aligned.
        initrd.resize(initrd.len().div_ceil(512) * 512, 0);
        initrd.extend(archive);
        write(&path, initrd)
    }

    pub(crate) fn boot(&self, command: Cmd) -> Cmd {
        command
            .arg("-kernel")
            .arg(self.files.path().join("linux"))
            .arg("-initrd")
            .arg(self.files.path().join("initrd"))
    }
}

pub(crate) fn qemu(timeout: &str) -> Cmd {
    Cmd::new("timeout")
        .args(["--kill-after=10", timeout, "qemu-system-aarch64"])
        .args([
            "-machine",
            "virt",
            "-cpu",
            "cortex-a72",
            "-accel",
            "tcg,thread=multi",
        ])
        // 4 GiB lets the guest's page cache hold the DVD medium instead of
        // reading it again through emulated I/O; GitHub's runners have 16 GB.
        .args([
            "-smp", "4", "-m", "4096", "-display", "none", "-monitor", "none",
        ])
        .args(["-no-reboot", "-serial", "stdio"])
}

/// QEMU treats commas as option separators and doubles them in option values.
pub(crate) fn drive_options(attachment: &str, path: &Path) -> OsString {
    let mut options = format!("{attachment},format=raw,file=").into_bytes();
    for &byte in path.as_os_str().as_bytes() {
        options.push(byte);
        if byte == b',' {
            options.push(byte);
        }
    }
    OsString::from_vec(options)
}

/// Run a d-i installation from a copy of `media`'s image onto a new 24 GiB
/// regular-file disk in `test_dir` (which must not exist), the way the
/// Chromebook runs it: the medium's own preseed at the installer's default
/// priority, the medium found through `kern_guid`, a network without internet,
/// and no preseed server. The test adds only the personal and disk answers
/// (`test_answers`), appended to the initrd's preseed.cfg. A question nobody
/// answers waits until the timeout, as it would on the device.
///
/// Powering off is not success: the installer's own logs on the target must
/// show that no step failed, that the medium was mounted by the TillyOS hook,
/// that "Configure the package manager" and tasksel ran, and that the
/// standard installation (both desktops, GDM and LightDM) was installed.
pub fn install(media: &Path, test_dir: &Path) -> Result<()> {
    let timeout = install_timeout(std::env::var_os("TILLYOS_VM_INSTALL_TIMEOUT").as_deref())?;
    let image = media.join(IMAGE_NAME);
    ensure(!test_dir.exists(), || {
        "preserve the previous test; choose a new test directory".into()
    })?;
    let boot = InstallerBoot::read(&image)?;
    let signed = immutable_installer_cmdline(&boot.signed)?;
    if let Some(parent) = test_dir.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    fs::DirBuilder::new()
        .mode(0o700)
        .create(test_dir)
        .at(test_dir)?;
    let medium = test_dir.join("medium.img");
    Cmd::new("cp")
        .args(["--reflink=auto", "--sparse=always"])
        .arg(&image)
        .arg(&medium)
        .run()?;
    let target = test_dir.join("target.img");
    File::create(&target)
        .at(&target)?
        .set_len(TARGET_BYTES)
        .at(&target)?;
    let before = sha256_file(&medium)?;

    boot.add_answers(&preseed(test_dir)?)?;
    // Depthcharge passes kern_guid in upper case; keep exercising that path.
    let append = installer_append(signed, &boot.kernel_guid.to_uppercase())?;
    let console = test_dir.join("console.log");
    let result = boot
        .boot(qemu(&timeout.to_string()))
        .arg("-append")
        .arg(&append)
        .arg("-drive")
        .arg(drive_options(SCRATCH_DRIVE, &medium))
        .arg("-drive")
        .arg(drive_options(SCRATCH_DRIVE, &target))
        // A network that DHCP configures but that reaches nothing: every
        // package must come from the DVD medium.
        .arg("-netdev")
        .arg(install_netdev(
            std::env::var("TILLYOS_VM_SSH_PORT").ok().as_deref(),
        )?)
        .args(["-device", "virtio-net-pci,netdev=net,romfile="])
        .stdout_to(&console);
    write(
        &test_dir.join("result.txt"),
        format!("qemu={}\nappend={append}\n", status_text(&result)),
    )?;
    ensure(sha256_file(&medium)? == before, || {
        "installation medium copy changed during installation".into()
    })?;
    if result.is_err()
        && let Err(error) = save_installer_syslog(test_dir)
    {
        eprintln!("Could not recover installer syslog from the target: {error}");
    }
    let log = fs::read(&console).at(&console);
    if let Ok(log) = &log {
        let progress = installer_progress(log);
        if !progress.is_empty() {
            eprintln!("Last installer progress markers:\n{}", progress.join("\n"));
        }
    }
    result.map_err(|e| {
        Error::invalid(format!(
            "QEMU installation did not complete ({e}); inspect {}",
            console.display()
        ))
    })?;
    ensure(contains(&log?, b"Power down"), || {
        format!("no power-off in {}", console.display())
    })?;
    let installer_ssh = Variant::from_cmdline(&boot.signed).is_some_and(Variant::has_log_volume);
    check_installed(test_dir, installer_ssh)
}

fn install_timeout(value: Option<&std::ffi::OsStr>) -> Result<u64> {
    let Some(value) = value else {
        return Ok(INSTALL_TIMEOUT_SECONDS);
    };
    value
        .to_str()
        .and_then(|value| value.parse().ok())
        .filter(|seconds| *seconds > 0)
        .ok_or_else(|| {
            Error::invalid("TILLYOS_VM_INSTALL_TIMEOUT must be a positive number of seconds")
        })
}

/// The install network. `TILLYOS_VM_SSH_PORT` (local runs only, unset in CI)
/// forwards that port to the guest's SSH, to watch the installation through
/// the installer's network-console; the guest still reaches nothing outside.
fn install_netdev(ssh_port: Option<&str>) -> Result<String> {
    let mut netdev = String::from("user,id=net,restrict=on");
    if let Some(port) = ssh_port {
        let port: u16 =
            port.parse().ok().filter(|port| *port > 0).ok_or_else(|| {
                Error::invalid(format!("TILLYOS_VM_SSH_PORT is not a port: {port}"))
            })?;
        netdev.push_str(&format!(",hostfwd=tcp:0.0.0.0:{port}-:22"));
    }
    Ok(netdev)
}

/// The last progress markers. d-i draws its text screen with cursor movements
/// instead of newlines, so a marker usually follows screen output on its line.
fn installer_progress(log: &[u8]) -> Vec<String> {
    let log = String::from_utf8_lossy(log);
    let recent: Vec<_> = log
        .lines()
        .rev()
        .filter_map(|line| line.rsplit_once(PROGRESS_PREFIX))
        .take(12)
        .map(|(_, marker)| marker.to_owned())
        .collect();
    recent.into_iter().rev().collect()
}

fn immutable_installer_cmdline(signed: &str) -> Result<&'static str> {
    match Variant::from_cmdline(signed) {
        // The smoke test exercises FAT writes. The full install checks that
        // the source medium stays byte-identical.
        Some(Variant::Standard | Variant::DebugVol) => Ok(Variant::Standard.cmdline()),
        _ => Err(Error::invalid(
            "immutable-medium installation test requires graphical media without verbose diagnostics",
        )),
    }
}

/// The signed installer command line with the real GUID substituted, plus the
/// serial console and Depthcharge's `cros_secure` before `---`. Nothing that
/// changes how d-i runs (no `auto`, `priority` or preseed `url`): the
/// Chromebook boots without them. The last console is the serial port so
/// QEMU's log shows d-i; the target inherits console=tty0 from the signed part.
pub fn installer_append(signed: &str, guid: &str) -> Result<String> {
    ensure(signed.contains("kern_guid=%U"), || {
        "signed command line lacks kern_guid=%U".into()
    })?;
    let signed = signed.replace("kern_guid=%U", &format!("kern_guid={guid}"));
    let test = "console=ttyAMA0 cros_secure";
    Ok(match signed.split_once(" --- ") {
        Some((before, after)) => format!("{before} {test} --- {after}"),
        None => format!("{signed} {test}"),
    })
}

/// Test-only answers with random credentials kept in the private test directory.
fn preseed(test_dir: &Path) -> Result<String> {
    let mut random = [0u8; 32];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut random))
        .at(Path::new("/dev/urandom"))?;
    let hash = Cmd::new("openssl")
        .args(["passwd", "-6", "-stdin"])
        .stdin(format!("{}\n", hex(&random)).into_bytes())
        .text()?
        .trim()
        .to_owned();
    ensure(hash.starts_with("$6$"), || {
        "openssl did not produce a SHA-512 crypt hash".into()
    })?;
    let expected = test_dir.join("expected-password-hash");
    write(&expected, format!("{hash}\n"))?;
    fs::set_permissions(&expected, fs::Permissions::from_mode(0o600)).at(&expected)?;
    Ok(test_answers(&hash))
}

/// The answers the test adds to the medium's own preseed.cfg: the personal,
/// network-name and disk questions a person answers on the device. It never
/// answers a question the medium answers itself (such as where packages come
/// from) or one d-i would not show (such as `pkgsel/upgrade`), so the test
/// installs the way a real installation does.
fn test_answers(hash: &str) -> String {
    format!(
        "d-i debian-installer/locale string en_GB.UTF-8
d-i keyboard-configuration/xkb-keymap select gb
d-i netcfg/choose_interface select auto
d-i netcfg/get_nameservers string 10.0.2.3
d-i netcfg/get_domain string {GUEST_DOMAIN}
d-i passwd/root-login boolean false
d-i passwd/user-fullname string Disposable VM Test
d-i passwd/username string vmtest
d-i passwd/user-password-crypted password {hash}
d-i clock-setup/utc boolean true
d-i time/zone string Europe/London
d-i partman-auto/disk string /dev/vdb
d-i partman-auto/method string regular
d-i partman-auto/choose_recipe select tillyos
d-i partman-partitioning/confirm_write_new_label boolean true
d-i partman/choose_partition select finish
d-i partman/confirm boolean true
d-i partman/confirm_nooverwrite boolean true
d-i partman-basicfilesystems/no_swap boolean false
d-i depthcharge-tools-installer/board string magneton
d-i finish-install/reboot_in_progress note
d-i debian-installer/exit/poweroff boolean true
"
    )
}

/// The medium's preseed.cfg followed by the test answers, as one archive to
/// append to the installer initrd (the last /preseed.cfg wins).
fn answers_archive(initrd_cpio: &[u8], answers: &str) -> Result<Vec<u8>> {
    let entries = newc::parse(initrd_cpio)?;
    let shipped = entries
        .get("preseed.cfg")
        .filter(|entry| entry.is_regular_file())
        .ok_or_else(|| Error::invalid("the installer initrd has no preseed.cfg"))?;
    let mut data = shipped.data.clone();
    if !data.ends_with(b"\n") {
        data.push(b'\n');
    }
    data.extend_from_slice(b"# tillyos test install: personal and disk answers only\n");
    data.extend_from_slice(answers.as_bytes());
    let preseed = std::str::from_utf8(&shipped.data)
        .map_err(|_| Error::invalid("installer preseed is not UTF-8"))?;
    let early = preseed
        .lines()
        .rev()
        .find(|line| line.starts_with("d-i preseed/early_command string "))
        .ok_or_else(|| Error::invalid("installer preseed has no early command"))?;
    // Run from preseed's own command, after it generates the suggestion.
    // The separate startup hook left the hostname prompt visible in QEMU.
    data.extend_from_slice(format!("{early} && {ACCEPT_HOSTNAME_HOOK}\n").as_bytes());
    newc::write(&[
        newc::Record {
            name: "preseed.cfg".into(),
            fields: [1, 0o100644, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
            data,
        },
        newc::Record {
            name: ACCEPT_HOSTNAME_HOOK.trim_start_matches('/').into(),
            fields: [3, 0o100755, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
            data: ACCEPT_HOSTNAME.to_vec(),
        },
        newc::Record {
            name: PROGRESS_HOOK.into(),
            fields: [2, 0o100644, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
            data: include_bytes!("emulate-progress.sh").to_vec(),
        },
    ])
}

/// Read an installed target file in place, including after a guest timeout.
fn read_target_file(test_dir: &Path, path: &str) -> Result<String> {
    let image = test_dir.join("target.img");
    let parts = gpt::read_contiguous(&image)?;
    let root = format!("target.img?offset={}", guided_root(&parts)?.first * 512);
    let data = Cmd::new("debugfs")
        .cwd(test_dir)
        .arg("-R")
        .arg(format!("cat {path}"))
        .arg(&root)
        .output()?;
    ensure(!data.is_empty(), || {
        format!("missing or empty target file {path}")
    })?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

fn save_installer_syslog(test_dir: &Path) -> Result<String> {
    let syslog = read_target_file(test_dir, "/var/log/installer/syslog")?;
    let saved = test_dir.join("installer-syslog.log");
    write(&saved, &syslog)?;
    Ok(syslog)
}

fn check_installed(test_dir: &Path, installer_ssh: bool) -> Result<()> {
    let syslog = save_installer_syslog(test_dir)?;
    // An empty or missing sources.list is reported by the check itself.
    let sources = read_target_file(test_dir, "/etc/apt/sources.list").unwrap_or_default();
    check_installer_run(&InstallerRun {
        syslog: &syslog,
        installer_status: &read_target_file(test_dir, "/var/log/installer/status")?,
        target_status: &read_target_file(test_dir, "/var/lib/dpkg/status")?,
        sources_list: &sources,
        hostname: &read_target_file(test_dir, "/etc/hostname")?,
        installer_ssh,
    })
    .map_err(|e| {
        Error::invalid(format!(
            "{e}\ninspect {}",
            test_dir.join("installer-syslog.log").display()
        ))
    })
}

/// The installer's own records of a powered-off installation, read from the
/// target disk.
struct InstallerRun<'a> {
    syslog: &'a str,
    /// `/var/log/installer/status`: the installer's udebs.
    installer_status: &'a str,
    /// The installed system's dpkg status.
    target_status: &'a str,
    /// The installed system's `/etc/apt/sources.list`, written by apt-setup.
    sources_list: &'a str,
    hostname: &'a str,
    installer_ssh: bool,
}

/// What the installer's own logs must show after a powered-off installation.
/// Reports every problem at once: one emulated installation takes hours.
fn check_installer_run(run: &InstallerRun) -> Result<()> {
    let mut problems = Vec::new();
    let hostname = run.hostname.trim();
    if hostname
        .strip_prefix("tillyos-")
        .filter(|suffix| suffix.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|suffix| suffix.parse::<u32>().ok())
        .is_none()
    {
        problems.push(format!(
            "expected the generated TillyOS hostname, got {hostname:?}"
        ));
    }
    if !run.syslog.contains("tillyos: DVD packages: ") {
        problems
            .push("dvd-medium.sh did not mount the medium, as it does on the Chromebook".into());
    }
    let failed: Vec<&str> = run
        .syslog
        .lines()
        .filter(|line| {
            line.contains("main-menu[")
                && ((line.contains("Menu item '") && line.contains("' failed."))
                    || (line.contains("Configuring '")
                        && line.contains("' failed with error code")))
        })
        .collect();
    if !failed.is_empty() {
        problems.push(format!("installer steps failed:\n{}", failed.join("\n")));
    }
    let udebs = installed_packages(run.installer_status);
    for udeb in ["apt-setup-udeb", "pkgsel"] {
        if !udebs.contains_key(udeb) {
            problems.push(format!("the installer never loaded or configured {udeb}"));
        }
    }
    match (run.installer_ssh, udebs.contains_key("network-console")) {
        (true, false) => problems.push("diagnostic media did not load network-console".into()),
        (false, true) => problems.push("standard media unexpectedly loaded network-console".into()),
        _ => {}
    }
    // apt-cdrom-setup is optional priority: only cdrom-detect, or the TillyOS
    // hook in its place, asks anna for it. Without it apt-setup has no source.
    // An entry for the medium is not enough evidence: base-installer writes
    // one too, and it stays when apt-setup fails. Only apt-cdrom-setup's own
    // finish-install hook disables the entry and adds this note. (The
    // installer's udeb status does not list apt-cdrom-setup, see #42.)
    let disabled_entry = run
        .sources_list
        .lines()
        .any(|line| line.starts_with("#deb cdrom:"));
    if !disabled_entry || !run.sources_list.contains(CDROM_DISABLED_NOTE) {
        problems.push(format!(
            "apt-cdrom-setup did not set up and then disable the medium as a package source; \
             sources.list:\n{}",
            run.sources_list
        ));
    }
    if !run.syslog.contains("pkgsel: starting tasksel") {
        problems.push("tasksel never installed the desktop".into());
    }
    // Debian's hook runners (pkgsel, finish-install, base-installer) only log
    // a failed hook and carry on, so a TillyOS hook can fail unnoticed.
    for line in run.syslog.lines() {
        if line.contains("tillyos") && line.contains(" returned error code ") {
            problems.push(format!("a TillyOS installer hook failed: {line}"));
        }
        // Hooks that continue without a package log it and exit successfully.
        if line.contains("tillyos: ") && line.contains("not installed") {
            problems.push(format!(
                "a TillyOS hook could not install a package: {line}"
            ));
        }
        if line.contains("tillyos: ") && DEGRADED.iter().any(|text| line.contains(text)) {
            problems.push(format!("a TillyOS hook skipped part of its work: {line}"));
        }
    }
    let packages = installed_packages(run.target_status);
    for package in STANDARD_INSTALLATION {
        if !packages.contains_key(package) {
            problems.push(format!(
                "{package} from the standard installation was not installed"
            ));
        }
    }
    let unfinished = unfinished_packages(run.target_status);
    if !unfinished.is_empty() {
        problems.push(format!(
            "packages are not completely installed: {}",
            unfinished.join(", ")
        ));
    }
    ensure(problems.is_empty(), || problems.join("\n"))
}

/// Packages that dpkg left unpacked, half-configured or waiting for triggers.
fn unfinished_packages(status: &str) -> Vec<String> {
    status
        .split("\n\n")
        .filter_map(|paragraph| {
            let field = |key: &str| paragraph.lines().find_map(|line| line.strip_prefix(key));
            let state = field("Status: ")?;
            let finished = ["ok installed", "ok config-files", "ok not-installed"]
                .iter()
                .any(|end| state.ends_with(end));
            (!finished).then(|| format!("{} ({state})", field("Package: ").unwrap_or("?")))
        })
        .collect()
}

fn status_text(result: &Result<()>) -> String {
    match result {
        Ok(()) => "exit 0".into(),
        Err(e) => e.to_string(),
    }
}

pub(crate) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[derive(Debug, PartialEq, Eq)]
struct Slot {
    successful: bool,
    priority: u64,
    tries: u64,
    sha256: String,
}

fn slots(image: &Path) -> Result<Vec<Slot>> {
    let parts = gpt::read_contiguous(image)?;
    let mut slots = Vec::new();
    for part in parts.iter().take(2) {
        slots.push(Slot {
            successful: part.successful(),
            priority: part.priority(),
            tries: part.tries(),
            sha256: fsutil::sha256_sectors(image, part.first, part.sectors())?,
        });
    }
    ensure(slots.len() == 2, || {
        "target has fewer than two kernel slots".into()
    })?;
    Ok(slots)
}

/// Boot a copy of the installed target from the slot the firmware would
/// choose, with that slot's own signed kernel, initrd and command line. Do what
/// `depthcharge-tools.service` does after a completed boot (`bless`), then run
/// Debian's `update-initramfs`, and check offline that the other slot holds a
/// one-shot try preferred over the still-successful booted slot. Firmware
/// fallback after a failed boot is not emulated.
pub fn kernel_update(test_dir: &Path) -> Result<()> {
    let dir = test_dir.join("update");
    ensure(!dir.exists(), || {
        format!("{} exists; run once per install", dir.display())
    })?;
    let original = test_dir.join("target.img");
    ensure(fs::metadata(&original).at(&original)?.is_file(), || {
        format!(
            "expected a regular-file virtual target at {}",
            original.display()
        )
    })?;
    fs::DirBuilder::new().mode(0o700).create(&dir).at(&dir)?;
    let image = dir.join("target.img");
    Cmd::new("cp")
        .args(["--reflink=auto", "--sparse=always"])
        .arg(&original)
        .arg(&image)
        .run()?;
    let parts = gpt::read_contiguous(&image)?;
    let root = format!("target.img?offset={}", guided_root(&parts)?.first * 512);
    let debugfs = |request: String| {
        Cmd::new("debugfs")
            .cwd(&dir)
            .arg("-R")
            .arg(request)
            .arg(&root)
            .text()
    };
    let releases: Vec<String> = debugfs("ls /boot".into())?
        .split_whitespace()
        .filter_map(|w| w.strip_prefix("vmlinuz-").map(str::to_owned))
        .collect();
    ensure(releases.len() == 1, || {
        format!("expected one installed kernel, found {releases:?}")
    })?;
    let release = &releases[0];
    let before = slots(&image)?;
    let booted = firmware_slot(&before)?;
    let boot = InstallerBoot::from_slot(&image, &parts[booted])?;
    // Every recipe with a swap partition also configures zram, so a missing
    // zram configuration must fail the check, not skip it.
    let expect_zram = parts.last().is_some_and(gpt::Partition::is_linux_swap);

    let script = format!(
        "/bin/sh -c 'set -x; uname -r; cat /proc/swaps; systemctl is-enabled depthcharge-tools.service && echo TILLYOS_BLESS_ENABLED; \
         depthchargectl bless; echo TILLYOS_BLESS_STATUS=$?; depthchargectl list; \
         update-initramfs -u -k {release}; echo TILLYOS_UPDATE_STATUS=$?; depthchargectl list'"
    );
    let append = target_append(&boot.signed, &boot.kernel_guid.to_uppercase(), &script)?;
    let console = dir.join("console.log");
    let result = boot
        .boot(qemu(UPDATE_TIMEOUT))
        .arg("-append")
        .arg(&append)
        .arg("-drive")
        .arg(drive_options(SCRATCH_DRIVE, &image))
        .args(["-nic", "none"])
        .stdout_to(&console);
    let after = slots(&image)?;
    write(
        &dir.join("result.txt"),
        format!(
            "release={release} booted_slot={}\nappend={append}\nqemu={}\nbefore={before:?}\nafter={after:?}\n",
            booted + 1,
            status_text(&result)
        ),
    )?;
    let log = fs::read(&console).at(&console)?;
    let fail = |what: &str| Error::invalid(format!("{what}; inspect {}", console.display()));
    result.map_err(|e| {
        fail(&format!(
            "emulated boot failed: {e}; last console lines:\n{}\n",
            console_tail(&log)
        ))
    })?;
    check_update(&UpdateRun {
        log: &log,
        release,
        booted,
        before: &before,
        after: &after,
        expect_zram,
    })
    .map_err(|e| fail(&e.to_string()))
}

/// The index of the slot Depthcharge tries first: the highest priority among
/// slots that are successful or have tries left, the first one on a tie.
fn firmware_slot(slots: &[Slot]) -> Result<usize> {
    let mut best: Option<usize> = None;
    for (index, slot) in slots.iter().enumerate() {
        let bootable = slot.priority > 0 && (slot.successful || slot.tries > 0);
        if bootable && best.is_none_or(|best| slot.priority > slots[best].priority) {
            best = Some(index);
        }
    }
    best.ok_or_else(|| Error::invalid(format!("the firmware would boot no slot: {slots:?}")))
}

/// The slot's signed command line as Depthcharge passes it, then the serial
/// console and the test script. The root device and every other parameter
/// must come from the signed command line.
fn target_append(signed: &str, guid: &str, script: &str) -> Result<String> {
    ensure(signed.contains("kern_guid=%U"), || {
        format!("the target's signed command line lacks kern_guid=%U: {signed}")
    })?;
    let signed = signed.replace("%U", guid);
    Ok(format!(
        "{signed} cros_secure console=ttyAMA0 systemd.run=\"{script}\" \
         systemd.run_success_action=poweroff systemd.run_failure_action=poweroff"
    ))
}

/// What an emulated kernel update left behind.
struct UpdateRun<'a> {
    log: &'a [u8],
    /// The installed kernel, which the signed slot must boot.
    release: &'a str,
    /// Index of the booted slot; the update must write the other one.
    booted: usize,
    before: &'a [Slot],
    after: &'a [Slot],
    expect_zram: bool,
}

/// The end of a guest console for an error message, without password lines
/// (as in the logs CI uploads).
fn console_tail(log: &[u8]) -> String {
    let text = String::from_utf8_lossy(log);
    let mut lines: Vec<&str> = text
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty() && !line.to_lowercase().contains("passw"))
        .take(30)
        .collect();
    lines.reverse();
    lines.join("\n")
}

/// Reports every problem at once, like `check_installer_run`.
fn check_update(run: &UpdateRun) -> Result<()> {
    let UpdateRun {
        log,
        release,
        booted,
        before,
        after,
        expect_zram,
    } = *run;
    let spare = 1 - booted;
    let text = String::from_utf8_lossy(log);
    // systemd prefixes the guest's /proc/swaps rows on the console:
    // "[   92.076558] sh[505]: /dev/zram0 partition 1999356 0 100".
    let priority = |device: &str| {
        text.lines().find_map(|line| {
            let mut columns = line.split_whitespace().skip_while(|word| *word != device);
            columns.next()?;
            if columns.next()? != "partition" {
                return None;
            }
            columns.nth(2)?.parse::<i32>().ok()
        })
    };
    let (ram, disk) = (priority("/dev/zram0"), priority("/dev/vda4"));
    // The kernel prints its command line, which holds the whole test script,
    // so a marker counts only as the output of the script's echo.
    let printed = |marker: &str| {
        text.lines().any(|line| {
            let line = line.trim_end();
            line == marker
                || line
                    .strip_suffix(marker)
                    .is_some_and(|prefix| prefix.ends_with("]: "))
        })
    };
    let mut problems = Vec::new();
    if expect_zram && !matches!((ram, disk), (Some(ram), Some(disk)) if ram > disk) {
        let rows: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("/dev/zram0") || line.contains("/dev/vda4"))
            .collect();
        problems.push(format!(
            "compressed RAM swap is missing or does not take priority over disk swap \
             (priorities read: /dev/zram0 {ram:?}, /dev/vda4 {disk:?}); console lines:\n{}",
            rows.join("\n")
        ));
    }
    for (passed, problem) in [
        (
            printed(release),
            "the signed slot did not boot the installed kernel",
        ),
        (
            printed("TILLYOS_BLESS_ENABLED"),
            "depthcharge-tools.service (boot success marking) is not enabled",
        ),
        (
            printed("TILLYOS_BLESS_STATUS=0"),
            "depthchargectl bless failed",
        ),
        (
            printed("TILLYOS_UPDATE_STATUS=0"),
            "update-initramfs or the depthcharge-tools hook failed",
        ),
        (
            after[booted].sha256 == before[booted].sha256,
            "the booted slot was overwritten",
        ),
        (
            after[spare].sha256 != before[spare].sha256,
            "the update did not write the other slot",
        ),
        (
            !after[spare].successful && after[spare].tries == 1,
            "updated slot is not a one-shot unverified try",
        ),
        (
            after[spare].priority > after[booted].priority,
            "updated slot is not preferred over the fallback",
        ),
        (
            after[booted].successful,
            "the booted fallback slot is not marked successful",
        ),
    ] {
        if !passed {
            problems.push(problem.into());
        }
    }
    ensure(problems.is_empty(), || {
        format!(
            "{}\nbooted slot: {}\nslots before: {before:?}\nslots after: {after:?}\n",
            problems.join("\n"),
            booted + 1
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reworded hook message would silently drop out of the check.
    #[test]
    fn degraded_messages_are_still_logged() -> Result<()> {
        let repo = crate::repo::Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        let lib = repo.overlay().join("usr/lib");
        let mut scripts = String::new();
        for relative in crate::fsutil::walk(&lib)? {
            let path = lib.join(relative);
            if path.is_file() {
                scripts.push_str(&crate::fsutil::read_text(&path)?);
            }
        }
        for text in DEGRADED {
            assert!(scripts.contains(text), "no hook logs {text:?}");
        }
        Ok(())
    }

    /// The installation test must install the way the medium does: it may
    /// answer the personal and disk questions, but never one the medium's
    /// preseed.cfg answers. (It once answered the package-source questions
    /// itself, so the path real installations took was never tested.)
    #[test]
    fn test_answers_never_override_the_medium() -> Result<()> {
        let repo = crate::repo::Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        let shipped = crate::fsutil::read_text(&repo.overlay().join("preseed.cfg"))?;
        let key = |line: &str| -> Option<String> {
            let mut words = line.split_whitespace();
            let owner = words.next()?;
            let question = words.next()?;
            (!owner.starts_with('#')).then(|| format!("{owner} {question}"))
        };
        let shipped_keys: Vec<String> = shipped.lines().filter_map(key).collect();
        assert!(shipped_keys.contains(&"d-i apt-setup/use_mirror".to_owned()));
        for line in test_answers("$6$hash").lines() {
            let Some(answer) = key(line) else { continue };
            assert!(
                !shipped_keys.contains(&answer),
                "the installation test overrides the medium's answer: {answer}"
            );
            assert!(
                !answer.contains("apt-setup/") && !answer.contains("mirror/"),
                "the installation test chooses its own package source: {answer}"
            );
        }
        Ok(())
    }

    #[test]
    fn qemu_drive_escapes_commas_and_preserves_filename_bytes() {
        let path = OsString::from_vec(b"/vm/archive, test\xff/target.img".to_vec());
        assert_eq!(
            drive_options("if=virtio", Path::new(&path)).as_bytes(),
            b"if=virtio,format=raw,file=/vm/archive,, test\xff/target.img"
        );
    }

    #[test]
    fn update_rejects_non_file_target_before_creating_output() -> Result<()> {
        let dir = fsutil::TempDir::new("tillyos-update-admission-")?;
        let target = dir.path().join("target.img");
        fs::create_dir(&target).at(&target)?;
        let error = kernel_update(dir.path())
            .err()
            .ok_or_else(|| Error::invalid("directory accepted as a test target"))?;
        assert!(error.to_string().contains("regular-file virtual target"));
        assert!(!dir.path().join("update").exists());
        Ok(())
    }

    #[test]
    fn report_cannot_admit_an_invalid_disk() -> Result<()> {
        let dir = fsutil::TempDir::new("tillyos-media-admission-")?;
        let media = dir.path().join("media");
        fs::create_dir_all(media.join("reports")).at(&media)?;
        write(&media.join(IMAGE_NAME), b"invalid GPT")?;
        write(
            &media.join("reports/kernel-verification.txt"),
            format!("Config:\n{}\n", Variant::Standard.cmdline()),
        )?;
        let test_dir = dir.path().join("install");
        assert!(install(&media, &test_dir).is_err());
        assert!(!test_dir.exists());
        let smoke_dir = dir.path().join("smoke");
        assert!(crate::smoke::run(&media, &smoke_dir).is_err());
        assert!(!smoke_dir.exists());
        Ok(())
    }

    #[test]
    fn immutable_install_uses_standard_boot_parameters() -> Result<()> {
        assert_eq!(
            immutable_installer_cmdline(Variant::DebugVol.cmdline())?,
            Variant::Standard.cmdline()
        );
        assert!(immutable_installer_cmdline(Variant::Standard.cmdline()).is_ok());
        assert!(immutable_installer_cmdline(Variant::Diagnostic.cmdline()).is_err());
        assert!(immutable_installer_cmdline("kern_guid=%U unknown").is_err());
        Ok(())
    }

    /// Only the serial console and Depthcharge's cros_secure are added: no
    /// parameter that changes how d-i runs. (The test once booted with
    /// `auto=true priority=critical` and a preseed URL, an installation the
    /// Chromebook never does, and missed a failing package-manager step.)
    #[test]
    fn append_adds_nothing_that_changes_how_the_installer_runs() -> Result<()> {
        let signed = "console=tty0 kern_guid=%U --- quiet";
        assert_eq!(
            installer_append(signed, "ABCD")?,
            "console=tty0 kern_guid=ABCD console=ttyAMA0 cros_secure --- quiet"
        );
        let append = installer_append(Variant::Standard.cmdline(), "ABCD")?;
        for word in append.split_whitespace() {
            assert!(
                ![
                    "auto",
                    "priority",
                    "url",
                    "preseed",
                    "file",
                    "DEBIAN_FRONTEND"
                ]
                .iter()
                .any(|key| word.starts_with(&format!("{key}=")))
                    && !word.contains('/'),
                "{word} changes how d-i runs"
            );
        }
        assert!(installer_append("console=tty0 --- quiet", "ABCD").is_err());
        Ok(())
    }

    #[test]
    fn install_check_requires_the_generated_hostname() {
        let status = target_status();
        for hostname in ["debian", "tillyos", "tillyos-office", "tillyos-+1"] {
            let input = InstallerRun {
                hostname,
                ..run(SYSLOG, UDEBS, &status)
            };
            let error = check_installer_run(&input).err().map(|e| e.to_string());
            assert!(error.is_some_and(|e| e.contains("expected the generated TillyOS hostname")));
        }
    }

    /// The answers ride in the initrd after the medium's own preseed.cfg,
    /// which is kept whole, so the medium's answers still apply.
    #[test]
    fn answers_extend_the_mediums_preseed() -> Result<()> {
        let mut initrd = newc::entry(
            "preseed.cfg",
            b"d-i apt-setup/use_mirror boolean false\n\
                d-i preseed/early_command string /usr/lib/tillyos/dvd-medium.sh",
            0o100644,
        );
        initrd.extend(newc::entry("TRAILER!!!", b"", 0));
        let archive = answers_archive(&initrd, "d-i passwd/username string vmtest\n")?;
        let mut both = initrd.clone();
        both.extend(&archive);
        let entries = newc::parse(&both)?;
        assert_eq!(
            entries[PROGRESS_HOOK].data,
            include_bytes!("emulate-progress.sh")
        );
        let hostname_hook = &entries[ACCEPT_HOSTNAME_HOOK.trim_start_matches('/')];
        assert_eq!(hostname_hook.mode, 0o100755);
        let hostname_hook = String::from_utf8(hostname_hook.data.clone())
            .map_err(|_| Error::invalid("hostname hook is not UTF-8"))?;
        let hostname_hook = hostname_hook.replace(
            ". /usr/share/debconf/confmodule",
            r#"db_fset() { printf '%s\n' "$*"; }"#,
        );
        assert_eq!(
            Cmd::new("sh").arg("-c").arg(hostname_hook).text()?.trim(),
            "netcfg/get_hostname seen true"
        );
        let preseed = String::from_utf8(entries["preseed.cfg"].data.clone())
            .map_err(|_| Error::invalid("not UTF-8"))?;
        assert!(
            preseed.starts_with("d-i apt-setup/use_mirror boolean false\n")
                && preseed.contains("d-i passwd/username string vmtest\n")
                && preseed.ends_with(&format!(
                    "d-i preseed/early_command string /usr/lib/tillyos/dvd-medium.sh && {ACCEPT_HOSTNAME_HOOK}\n"
                )),
            "{preseed}"
        );
        let mut without = newc::entry("init", b"#!/bin/sh", 0o100755);
        without.extend(newc::entry("TRAILER!!!", b"", 0));
        assert!(answers_archive(&without, "").is_err());
        Ok(())
    }

    #[test]
    fn install_timeout_keeps_the_local_default_and_accepts_a_ci_override() -> Result<()> {
        use std::ffi::OsStr;

        assert_eq!(install_timeout(None)?, 21_600);
        assert_eq!(install_timeout(Some(OsStr::new("18000")))?, 18_000);
        for invalid in ["", "0", "5m", "--help"] {
            assert!(install_timeout(Some(OsStr::new(invalid))).is_err());
        }
        Ok(())
    }

    #[test]
    fn timeout_diagnostics_show_the_latest_progress_markers() {
        let mut console = String::from("early boot output\n");
        for step in 0..15 {
            console.push_str(&format!("TILLYOS-PROGRESS selected step-{step}\r\n"));
        }
        console.push_str("unrelated output\n");
        let recent = installer_progress(console.as_bytes());
        assert_eq!(recent.len(), 12);
        assert_eq!(recent.first().map(String::as_str), Some("selected step-3"));
        assert_eq!(recent.last().map(String::as_str), Some("selected step-14"));
    }

    const UDEBS: &str = "Package: apt-setup-udeb\nStatus: install ok installed\nVersion: 1:0.198\n\n\
        Package: pkgsel\nStatus: install ok installed\nVersion: 0.85\n\n\
        Package: network-console\nStatus: install ok installed\nVersion: 1.100\n";
    const SYSLOG: &str = "Dec  4 20:40:00 tillyos: DVD packages: /dev/vda2 mounted at /cdrom (TillyOS)\n\
        Dec  4 20:41:00 main-menu[946]: INFO: Menu item 'apt-setup-udeb' selected\n\
        Dec  4 20:42:00 pkgsel: starting tasksel\n";
    /// apt-setup's entry for the medium after finish-install disabled it.
    const SOURCES: &str = "#deb cdrom:[Debian GNU/Linux 13 _Trixie_]/ trixie main non-free-firmware\n\n\
        # This system was installed using removable media other than\n\
        # CD/DVD/BD (e.g. USB stick, SD card, ISO image file).\n\
        # The matching \"deb cdrom\" entries were disabled at the end\n\
        # of the installation process.\n";

    fn run<'a>(syslog: &'a str, udebs: &'a str, target: &'a str) -> InstallerRun<'a> {
        InstallerRun {
            syslog,
            installer_status: udebs,
            target_status: target,
            sources_list: SOURCES,
            hostname: "tillyos-4294967295\n",
            installer_ssh: true,
        }
    }

    fn target_status() -> String {
        STANDARD_INSTALLATION
            .into_iter()
            .map(|p| format!("Package: {p}\nStatus: install ok installed\nVersion: 3.81\n"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_complete_installation_passes() -> Result<()> {
        check_installer_run(&run(SYSLOG, UDEBS, &target_status()))
    }

    /// The Magneton installation of 2026-12-04: cdrom-detect never queued
    /// apt-cdrom-setup, "Configure the package manager" failed, and the
    /// installer still reached the end and powered off.
    #[test]
    fn the_magneton_package_manager_failure_fails_the_test() {
        let syslog = format!(
            "{SYSLOG}Dec  4 20:41:01 main-menu[946]: WARNING **: Configuring 'apt-setup-udeb' failed with error code 1\n\
             Dec  4 20:41:01 main-menu[946]: WARNING **: Menu item 'apt-setup-udeb' failed.\n"
        );
        let error = check_installer_run(&run(&syslog, UDEBS, &target_status()))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("apt-setup-udeb"), "{error}");
    }

    /// base-installer's own entry for the medium, which is left when
    /// apt-setup fails, must not count as apt-cdrom-setup's work.
    #[test]
    fn the_medium_must_be_a_package_source() -> Result<()> {
        let status = target_status();
        check_installer_run(&run(SYSLOG, UDEBS, &status))?;
        let only_note = SOURCES.replace("#deb cdrom:", "#deb other:");
        for sources in [
            "",
            "# deb http://deb.debian.org/debian trixie main\n",
            "deb cdrom:[TillyOS]/ trixie main\n",
            "#deb cdrom:[TillyOS]/ trixie main\n",
            only_note.as_str(),
        ] {
            let without = InstallerRun {
                sources_list: sources,
                ..run(SYSLOG, UDEBS, &status)
            };
            let error = check_installer_run(&without)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            assert!(error.contains("apt-cdrom-setup"), "{error}");
        }
        Ok(())
    }

    /// One emulated installation takes hours, so a failure lists every problem.
    #[test]
    fn every_problem_is_reported_together() {
        let no_tasksel = SYSLOG.replace("pkgsel: starting tasksel", "pkgsel: finishing up");
        let without_ssh = UDEBS.replace("Package: network-console", "Package: other");
        let status = target_status().replace("Package: task-desktop\n", "Package: x\n");
        let error = check_installer_run(&run(&no_tasksel, &without_ssh, &status))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        for problem in [
            "network-console",
            "tasksel never installed the desktop",
            "task-desktop from",
        ] {
            assert!(error.contains(problem), "{problem}: {error}");
        }
    }

    #[test]
    fn the_install_network_is_restricted_and_forwards_ssh_only_on_request() -> Result<()> {
        assert_eq!(install_netdev(None)?, "user,id=net,restrict=on");
        assert_eq!(
            install_netdev(Some("2222"))?,
            "user,id=net,restrict=on,hostfwd=tcp:0.0.0.0:2222-:22"
        );
        for bad in ["", "0", "65536", "22,hostfwd=tcp::1-:1"] {
            assert!(install_netdev(Some(bad)).is_err(), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn a_diagnostic_installer_without_ssh_fails_the_test() {
        let without_ssh = UDEBS.replace("Package: network-console", "Package: other");
        let error = check_installer_run(&run(SYSLOG, &without_ssh, &target_status()))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("network-console"), "{error}");
    }

    #[test]
    fn standard_media_must_not_load_installer_ssh() -> Result<()> {
        let target = target_status();
        let without_ssh = UDEBS.replace("Package: network-console", "Package: other");
        let standard = InstallerRun {
            installer_ssh: false,
            ..run(SYSLOG, &without_ssh, &target)
        };
        check_installer_run(&standard)?;
        let with_ssh = InstallerRun {
            installer_status: UDEBS,
            ..standard
        };
        let error = check_installer_run(&with_ssh).err().map(|e| e.to_string());
        assert!(error.is_some_and(|e| e.contains("unexpectedly loaded network-console")));
        Ok(())
    }

    #[test]
    fn a_missing_standard_installation_fails_the_test() {
        let no_tasksel = SYSLOG.replace("pkgsel: starting tasksel", "pkgsel: finishing up");
        assert!(check_installer_run(&run(&no_tasksel, UDEBS, &target_status())).is_err());
        for missing in ["task-gnome-desktop", "task-xfce-desktop", "gdm3", "lightdm"] {
            let status = target_status().replace(&format!("Package: {missing}\n"), "Package: x\n");
            assert!(
                check_installer_run(&run(SYSLOG, UDEBS, &status)).is_err(),
                "{missing}"
            );
        }
        let unpacked = target_status().replace(
            "Package: task-ssh-server\nStatus: install ok installed",
            "Package: task-ssh-server\nStatus: install ok unpacked",
        );
        assert!(check_installer_run(&run(SYSLOG, UDEBS, &unpacked)).is_err());
    }

    #[test]
    fn a_failed_hook_fails_the_installation_test() {
        let failed_hook = format!(
            "{SYSLOG}Dec  4 20:42:00 pkgsel: warning: /usr/lib/pre-pkgsel.d/10tillyos-apps.sh returned error code 1\n"
        );
        assert!(check_installer_run(&run(&failed_hook, UDEBS, &target_status())).is_err());
        // The Magneton installation of 2026-12-05: the kernel policy hook
        // failed and the installation carried on.
        let failed_finish = format!(
            "{SYSLOG}Dec  5 00:51:25 finish-install: warning: /usr/lib/finish-install.d/08tillyos-kernel-policy.sh returned error code 1\n"
        );
        let error = check_installer_run(&run(&failed_finish, UDEBS, &target_status()))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("08tillyos-kernel-policy.sh"), "{error}");
    }

    /// A hook that carries on without its packages still exits 0.
    #[test]
    fn a_hook_that_skips_its_work_fails_the_installation_test() {
        assert!(check_installer_run(&run(SYSLOG, UDEBS, &target_status())).is_ok());
        let skipped =
            format!("{SYSLOG}Dec  5 00:40:00 tillyos: Could not restore Debian's task list\n");
        let error = check_installer_run(&run(&skipped, UDEBS, &target_status()))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("skipped part of its work"), "{error}");
    }

    /// The medium must be found by the TillyOS hook, as on the Chromebook,
    /// not by cdrom-detect's own search.
    #[test]
    fn a_medium_not_mounted_by_the_hook_fails_the_test() {
        let syslog = SYSLOG.replace("tillyos: DVD packages:", "cdrom-detect: Detected CD");
        assert!(check_installer_run(&run(&syslog, UDEBS, &target_status())).is_err());
    }
    fn slot(successful: bool, priority: u64, tries: u64, sha: &str) -> Slot {
        Slot {
            successful,
            priority,
            tries,
            sha256: sha.into(),
        }
    }

    /// Console lines from installer candidate run 47664236514, with the
    /// `uname -r` output the test now asks for.
    const UPDATE_LOG: &str = "[    0.000000] Linux version 7.3.4+deb13-arm64 (debian-kernel@lists.debian.org)\r\n\
        [    0.000000] Kernel command line: systemd.run=\"/bin/sh -c 'set -x; systemctl is-enabled depthcharge-tools.service && echo TILLYOS_BLESS_ENABLED; depthchargectl bless'\"\r\n\
        [   25.647867] Adding 1999356k swap on /dev/zram0.  Priority:100 extents:1\r\n\
        [   92.035068] sh[500]: 7.3.4+deb13-arm64\r\n\
        [   92.045068] sh[501]: + cat /proc/swaps\r\n\
        [   92.074611] sh[505]: Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\r\n\
        [   92.076558] sh[505]: /dev/zram0                              partition\t1999356\t\t0\t\t100\r\n\
        [   92.078149] sh[505]: /dev/vda4                               partition\t8388604\t\t0\t\t-1\r\n\
        [   92.210347] sh[501]: TILLYOS_BLESS_ENABLED\r\n\
        [   95.783037] sh[501]: TILLYOS_BLESS_STATUS=0\r\n\
        [   98.742804] sh[501]: + update-initramfs -u -k 7.3.4+deb13-arm64\r\n\
        [  293.954642] sh[501]: TILLYOS_UPDATE_STATUS=0\r\n";

    /// The slots that run's installation left: both written, slot 2 preferred.
    fn installed_slots() -> [Slot; 2] {
        [slot(false, 1, 1, "a"), slot(false, 2, 1, "b")]
    }

    fn update_error(log: &str, after: &[Slot], expect_zram: bool) -> String {
        check_update(&UpdateRun {
            log: log.as_bytes(),
            release: "7.3.4+deb13-arm64",
            booted: 1,
            before: &installed_slots(),
            after,
            expect_zram,
        })
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default()
    }

    /// Break one thing at a time: exactly that problem must be reported.
    #[test]
    fn each_kernel_update_problem_is_detected_on_its_own() {
        let good = || [slot(false, 2, 1, "c"), slot(true, 1, 1, "b")];
        assert_eq!(update_error(UPDATE_LOG, &good(), true), "");
        for (output, problem) in [
            ("sh[500]: 7.3.4+deb13-arm64", "did not boot the installed"),
            ("sh[501]: TILLYOS_BLESS_ENABLED", "is not enabled"),
            ("sh[501]: TILLYOS_BLESS_STATUS=0", "bless failed"),
            ("sh[501]: TILLYOS_UPDATE_STATUS=0", "update-initramfs or"),
            ("sh[505]: /dev/zram0", "compressed RAM swap"),
            ("sh[505]: /dev/vda4", "compressed RAM swap"),
        ] {
            assert_eq!(UPDATE_LOG.matches(output).count(), 1, "{output}");
            let error = update_error(&UPDATE_LOG.replace(output, ""), &good(), true);
            assert!(
                error.starts_with(problem) || error.contains(problem),
                "{error}"
            );
            assert_eq!(problem_count(&error), 1, "{error}");
        }
        for (after, problem) in [
            (
                [slot(false, 2, 1, "c"), slot(true, 1, 1, "x")],
                "was overwritten",
            ),
            (
                [slot(false, 2, 1, "a"), slot(true, 1, 1, "b")],
                "did not write",
            ),
            ([slot(true, 2, 1, "c"), slot(true, 1, 1, "b")], "one-shot"),
            ([slot(false, 2, 0, "c"), slot(true, 1, 1, "b")], "one-shot"),
            (
                [slot(false, 1, 1, "c"), slot(true, 1, 1, "b")],
                "not preferred",
            ),
            (
                [slot(false, 2, 1, "c"), slot(false, 1, 1, "b")],
                "not marked successful",
            ),
        ] {
            let error = update_error(UPDATE_LOG, &after, true);
            assert!(error.contains(problem), "{problem}: {error}");
            assert_eq!(problem_count(&error), 1, "{error}");
        }
    }

    /// Problem lines come before the slot states; console lines start with "[".
    fn problem_count(error: &str) -> usize {
        error
            .lines()
            .take_while(|line| !line.starts_with("booted slot:"))
            .filter(|line| !line.starts_with('['))
            .count()
    }

    #[test]
    fn zram_must_have_a_higher_priority_than_the_disk() {
        let good = [slot(false, 2, 1, "c"), slot(true, 1, 1, "b")];
        for priority in ["\t-3\r", "\t-1\r"] {
            let log = UPDATE_LOG.replace("\t100\r", priority);
            let error = update_error(&log, &good, true);
            assert!(error.contains("/dev/vda4 Some(-1)"), "{error}");
            assert!(error.contains("sh[505]: /dev/zram0"), "{error}");
            assert_eq!(update_error(&log, &good, false), "");
        }
    }

    #[test]
    fn several_kernel_update_problems_are_reported_together() {
        let error = update_error("", &installed_slots(), true);
        for problem in ["compressed RAM swap", "is not enabled", "did not write"] {
            assert!(error.contains(problem), "{problem}: {error}");
        }
    }

    #[test]
    fn the_update_test_boots_the_slot_the_firmware_would() -> Result<()> {
        assert_eq!(firmware_slot(&installed_slots())?, 1);
        assert_eq!(
            firmware_slot(&[slot(false, 1, 1, "a"), slot(false, 0, 0, "b")])?,
            0
        );
        // No tries left and never successful: the firmware skips it.
        assert_eq!(
            firmware_slot(&[slot(true, 1, 0, "a"), slot(false, 2, 0, "b")])?,
            0
        );
        assert_eq!(
            firmware_slot(&[slot(true, 1, 0, "a"), slot(true, 1, 0, "b")])?,
            0
        );
        assert!(firmware_slot(&[slot(false, 0, 1, "a"), slot(false, 2, 0, "b")]).is_err());
        Ok(())
    }

    #[test]
    fn the_update_test_keeps_the_signed_command_line() -> Result<()> {
        assert_eq!(
            target_append(
                "kern_guid=%U console=tty0 root=UUID=1 ro quiet",
                "AB",
                "true"
            )?,
            "kern_guid=AB console=tty0 root=UUID=1 ro quiet cros_secure console=ttyAMA0 \
             systemd.run=\"true\" systemd.run_success_action=poweroff \
             systemd.run_failure_action=poweroff"
        );
        assert!(target_append("root=UUID=1 ro", "AB", "true").is_err());
        Ok(())
    }

    #[test]
    fn a_target_without_installer_logs_fails_the_installation_test() -> Result<()> {
        let dir = fsutil::TempDir::new("tillyos-no-target-")?;
        assert!(check_installed(dir.path(), false).is_err());
        Ok(())
    }

    /// Only main-menu's own failure messages count: each form alone fails the
    /// test, and similar text does not.
    #[test]
    fn each_failed_step_message_counts_and_similar_lines_do_not() {
        let result = |line: &str| {
            let syslog = format!("{SYSLOG}Dec  4 20:43:00 {line}\n");
            check_installer_run(&run(&syslog, UDEBS, &target_status()))
        };
        for failure in [
            "main-menu[946]: WARNING **: Configuring 'pkgsel' failed with error code 1",
            "main-menu[946]: WARNING **: Menu item 'pkgsel' failed.",
        ] {
            assert!(result(failure).is_err(), "{failure}");
        }
        for harmless in [
            "main-menu[946]: INFO: Menu item 'pkgsel' selected",
            "main-menu[946]: DEBUG: Configuring 'pkgsel'",
            "main-menu[946]: INFO: a probe of 'x' failed.",
            "main-menu[946]: INFO: a probe of 'x' failed with error code 1",
            "other[1]: Menu item 'pkgsel' failed.",
        ] {
            assert!(result(harmless).is_ok(), "{harmless}");
        }
    }

    #[test]
    fn a_package_a_hook_gave_up_on_fails_the_installation_test() {
        let message = "ca-certificates not installed";
        let syslog = format!("{SYSLOG}Dec  4 20:43:00 tillyos: {message}\n");
        let error = check_installer_run(&run(&syslog, UDEBS, &target_status()))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains(message), "{error}");
    }

    #[test]
    fn a_half_installed_package_fails_the_installation_test() {
        for state in [
            "half-configured",
            "unpacked",
            "triggers-pending",
            "half-installed",
        ] {
            let status = format!(
                "{}\nPackage: libexample\nStatus: install ok {state}\nVersion: 1\n",
                target_status()
            );
            let error = check_installer_run(&run(SYSLOG, UDEBS, &status))
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            assert!(error.contains("libexample"), "{state}: {error}");
        }
        let removed = format!(
            "{}\nPackage: old\nStatus: deinstall ok config-files\nVersion: 1\n",
            target_status()
        );
        assert!(check_installer_run(&run(SYSLOG, UDEBS, &removed)).is_ok());
    }

    /// Lines shaped like installer candidate run 47664236514's console.
    #[test]
    fn progress_markers_are_found_after_screen_output() {
        let log = b"TILLYOS-PROGRESS installer startup\r\n\
            \x1b[1;24r\x1b[4l\x1b[24;1H   TILLYOS-PROGRESS selected localechooser\r\n\
            Installed plymouth (arm64)  \x1b[44C\x1b[13;5HTILLYOS-PROGRESS configured 1500 target packages\r\n";
        assert_eq!(
            installer_progress(log),
            [
                "installer startup",
                "selected localechooser",
                "configured 1500 target packages"
            ]
        );
    }

    #[test]
    fn console_tail_keeps_the_end_without_password_lines() {
        let mut log = String::new();
        for line in 0..40 {
            log.push_str(&format!("line {line}\r\n\r\n"));
        }
        log.push_str("Password: example\r\nKernel panic\r\n");
        let tail = console_tail(log.as_bytes());
        assert!(tail.starts_with("line 11\n"), "{tail}");
        assert!(tail.ends_with("line 39\nKernel panic"), "{tail}");
    }
}
