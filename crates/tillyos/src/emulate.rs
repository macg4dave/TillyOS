//! Emulated installation tests on QEMU's generic `virt` machine.
//!
//! Only newly created regular files are attached to QEMU. These tests do not
//! emulate Depthcharge or Magneton hardware; see TESTING.md for what they prove.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{TcpListener, UdpSocket};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::error::{Error, IoContext, Result, ensure};
use crate::fsutil::{self, hex, sha256_file, write};
use crate::gpt;
use crate::kernel;
use crate::policy::{IMAGE_NAME, Variant};
use crate::process::Cmd;
use crate::target::guided_root;

const GUEST_HTTP_PORT: u16 = 18080;
/// Address QEMU forwards to the host's preseed server in the isolated network.
const GUEST_HTTP: &str = "10.0.2.100";
const GUEST_DNS: &str = "10.0.2.3";
const GUEST_HOSTNAME: &str = "tillyos-vm-test";
const GUEST_DOMAIN: &str = "test.invalid";
const DEFAULT_SYSLOG_PORT: u16 = 5514;
const INSTALL_TIMEOUT: &str = "3600";
const UPDATE_TIMEOUT: &str = "2400";
const TARGET_BYTES: u64 = 12 * 1024 * 1024 * 1024;

/// Private files extracted from the signed kernel slot of the image under test.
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
        let parts = gpt::read(image)?;
        let slot = parts
            .first()
            .filter(|part| part.is_chromeos_kernel())
            .ok_or_else(|| Error::invalid("installer image has no first ChromeOS kernel slot"))?;
        let files = fsutil::TempDir::new("tillyos-installer-boot-")?;
        let packed = files.path().join("packed");
        fsutil::copy_sectors(image, slot.first, slot.sectors(), &packed)?;
        let kernel = kernel::inspect(&packed, files.path())?;
        fs::remove_file(&packed).at(&packed)?;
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
        .args([
            "-smp", "4", "-m", "2048", "-display", "none", "-monitor", "none",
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

/// Run an unattended d-i installation from a copy of `media`'s image onto a
/// new 12 GiB regular-file disk in `test_dir` (which must not exist).
pub fn install(media: &Path, test_dir: &Path) -> Result<()> {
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

    let preseed = preseed(test_dir)?;
    let http_context = Path::new("preseed loopback listener");
    let listener = TcpListener::bind(("127.0.0.1", 0)).at(http_context)?;
    let http_address = listener.local_addr().at(http_context)?;
    let syslog_path = test_dir.join("syslog.log");
    let socket = UdpSocket::bind(("127.0.0.1", 0)).at(&syslog_path)?;
    let syslog_port = socket.local_addr().at(&syslog_path)?.port();
    // Depthcharge passes kern_guid in upper case; keep exercising that path.
    let append =
        installer_append_with_syslog(signed, &boot.kernel_guid.to_uppercase(), syslog_port)?;

    let stop = Arc::new(AtomicBool::new(false));
    let http = serve_preseed(listener, preseed, stop.clone())?;
    let syslog = match capture_syslog(socket, &syslog_path, stop.clone()) {
        Ok(syslog) => syslog,
        Err(error) => {
            stop.store(true, Ordering::Relaxed);
            join(http)?;
            return Err(error);
        }
    };
    let result = boot
        .boot(qemu(INSTALL_TIMEOUT))
        .arg("-append")
        .arg(&append)
        .arg("-drive")
        .arg(drive_options("if=virtio", &medium))
        .arg("-drive")
        .arg(drive_options("if=virtio", &target))
        // No internet: everything must come from the DVD medium. The guest
        // reaches only the preseed server, through GUEST_HTTP. `restrict` also
        // stops the remote syslog, so syslog.log stays empty; d-i keeps its
        // log in the target's /var/log/installer.
        // Start netcat per guest connection. A persistent chardev connects
        // during QEMU startup, before d-i can send its HTTP request.
        .arg("-netdev")
        .arg(format!(
            "user,id=net,restrict=on,guestfwd=tcp:{GUEST_HTTP}:{GUEST_HTTP_PORT}-cmd:nc {} {}",
            http_address.ip(),
            http_address.port()
        ))
        .args(["-device", "virtio-net-pci,netdev=net,romfile="])
        .stdout_to(&test_dir.join("console.log"));
    stop.store(true, Ordering::Relaxed);
    let http_result = join(http);
    let syslog_result = join(syslog);
    http_result?;
    syslog_result?;
    write(
        &test_dir.join("result.txt"),
        format!("qemu={}\nappend={append}\n", status_text(&result)),
    )?;
    ensure(sha256_file(&medium)? == before, || {
        "installation medium copy changed during installation".into()
    })?;
    result.map_err(|e| {
        Error::invalid(format!(
            "installation did not complete ({e}); inspect {}/console.log and syslog.log",
            test_dir.display()
        ))
    })?;
    let console = fs::read(test_dir.join("console.log")).at(test_dir)?;
    ensure(contains(&console, b"Power down"), || {
        format!("no power-off in {}/console.log", test_dir.display())
    })
}

fn immutable_installer_cmdline(signed: &str) -> Result<&'static str> {
    match Variant::from_cmdline(signed) {
        // The smoke test exercises FAT writes. The full install checks that
        // the source medium stays byte-identical and captures logs over syslog.
        Some(Variant::Standard | Variant::DebugVol) => Ok(Variant::Standard.cmdline()),
        _ => Err(Error::invalid(
            "immutable-medium installation test requires graphical media without verbose diagnostics",
        )),
    }
}

/// The signed installer command line with the real GUID substituted, plus
/// test-only parameters before `---`. The last console is the serial port so
/// QEMU's log shows d-i; the target inherits console=tty0 from the signed part.
pub fn installer_append(signed: &str, guid: &str) -> Result<String> {
    installer_append_with_syslog(signed, guid, DEFAULT_SYSLOG_PORT)
}

fn installer_append_with_syslog(signed: &str, guid: &str, syslog_port: u16) -> Result<String> {
    ensure(signed.contains("kern_guid=%U"), || {
        "signed command line lacks kern_guid=%U".into()
    })?;
    let signed = signed.replace("kern_guid=%U", &format!("kern_guid={guid}"));
    // netcfg runs before the HTTP preseed is available. Restricted DHCP
    // supplies an address without DNS, so answer these questions at boot.
    let test = format!(
        "console=ttyAMA0 auto=true priority=critical url=http://{GUEST_HTTP}:{GUEST_HTTP_PORT}/preseed.cfg \
         netcfg/get_nameservers={GUEST_DNS} netcfg/get_hostname={GUEST_HOSTNAME} netcfg/get_domain={GUEST_DOMAIN} \
         log_host=10.0.2.2 log_port={syslog_port} cros_secure"
    );
    Ok(match signed.split_once(" --- ") {
        Some((before, after)) => format!("{before} {test} --- {after}"),
        None => format!("{signed} {test}"),
    })
}

/// Test-only preseed with random credentials kept in the private test directory.
fn preseed(test_dir: &Path) -> Result<Vec<u8>> {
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
    Ok(test_answers(&hash).into_bytes())
}

/// The answers the test adds to the medium's own preseed.cfg: the personal
/// and disk questions a person answers. It never answers a question the
/// medium answers itself (such as where packages come from), so the test
/// installs the way a real installation does.
fn test_answers(hash: &str) -> String {
    format!(
        "d-i debian-installer/locale string en_GB.UTF-8
d-i keyboard-configuration/xkb-keymap select gb
d-i netcfg/choose_interface select auto
d-i passwd/root-login boolean false
d-i passwd/user-fullname string Disposable VM Test
d-i passwd/username string vmtest
d-i passwd/user-password-crypted password {hash}
d-i clock-setup/utc boolean true
d-i time/zone string Europe/London
d-i clock-setup/ntp boolean false
d-i partman-auto/disk string /dev/vdb
d-i partman-auto/method string regular
d-i partman-auto/choose_recipe select tillyos
d-i partman-partitioning/confirm_write_new_label boolean true
d-i partman/choose_partition select finish
d-i partman/confirm boolean true
d-i partman/confirm_nooverwrite boolean true
d-i partman-basicfilesystems/no_swap boolean false
d-i depthcharge-tools-installer/board string magneton
tasksel tasksel/first multiselect standard, desktop, gnome-desktop, ssh-server
d-i pkgsel/upgrade select none
popularity-contest popularity-contest/participate boolean false
d-i finish-install/reboot_in_progress note
d-i debian-installer/exit/poweroff boolean true
"
    )
}

/// Serve `body` to every HTTP request on 127.0.0.1 (QEMU user networking maps
/// the guest's 10.0.2.2 there) until `stop` is set. The accept loop polls so
/// it can notice `stop`; the poll interval is not a retry of a failure.
fn serve_preseed(
    listener: TcpListener,
    body: Vec<u8>,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<Result<()>>> {
    let context = Path::new("preseed loopback listener");
    listener.set_nonblocking(true).at(context)?;
    Ok(thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).at(context)?;
                    let timeout = Some(Duration::from_secs(2));
                    stream.set_read_timeout(timeout).at(context)?;
                    stream.set_write_timeout(timeout).at(context)?;
                    let mut request = [0u8; 4096];
                    match stream.read(&mut request) {
                        Ok(0) => continue,
                        Ok(_) => {}
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            continue;
                        }
                        Err(error) => return Err(error).at(context),
                    }
                    let header = format!(
                        "HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    );
                    stream
                        .write_all(header.as_bytes())
                        .and_then(|()| stream.write_all(&body))
                        .at(context)?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(200));
                }
                Err(e) => return Err(e).at(context),
            }
        }
        Ok(())
    }))
}

/// Append d-i's remote syslog datagrams to `log` until `stop` is set.
fn capture_syslog(
    socket: UdpSocket,
    log: &Path,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<Result<()>>> {
    socket
        .set_read_timeout(Some(Duration::from_millis(500)))
        .at(log)?;
    let path = log.to_path_buf();
    let mut file = File::create(&path).at(&path)?;
    Ok(thread::spawn(move || {
        let mut buffer = vec![0u8; 65536];
        while !stop.load(Ordering::Relaxed) {
            match socket.recv(&mut buffer) {
                Ok(n) => {
                    let line = buffer[..n].strip_suffix(b"\n").unwrap_or(&buffer[..n]);
                    file.write_all(line)
                        .and_then(|()| file.write_all(b"\n"))
                        .at(&path)?;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => return Err(e).at(&path),
            }
        }
        Ok(())
    }))
}

fn join(handle: JoinHandle<Result<()>>) -> Result<()> {
    handle
        .join()
        .map_err(|_| Error::invalid("test helper thread panicked"))?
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
    let parts = gpt::read(image)?;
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

/// Boot a copy of the installed target with slot 1 as the booted partition,
/// do what `depthcharge-tools.service` does after a completed boot (`bless`),
/// then run Debian's `update-initramfs`, and check offline that slot 2 holds a
/// one-shot try preferred over the still-successful slot 1. Firmware fallback
/// after a failed boot is not emulated.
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
    let parts = gpt::read(&image)?;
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
    let vmlinuz = dir.join("vmlinuz");
    let initrd = dir.join("initrd.img");
    debugfs(format!("dump /boot/vmlinuz-{release} vmlinuz"))?;
    debugfs(format!("dump /boot/initrd.img-{release} initrd.img"))?;
    ensure(file_nonempty(&vmlinuz) && file_nonempty(&initrd), || {
        "cannot read the target kernel/initrd".into()
    })?;
    let root_uuid = debugfs("stats".into())?
        .lines()
        .find_map(|l| {
            l.strip_prefix("Filesystem UUID:")
                .map(|u| u.trim().to_owned())
        })
        .ok_or_else(|| Error::invalid("cannot read the target root UUID"))?;
    let current = parts[0].partuuid();
    let before = slots(&image)?;

    let script = format!(
        "/bin/sh -c 'set -x; systemctl is-enabled depthcharge-tools.service && echo TILLYOS_BLESS_ENABLED; \
         depthchargectl bless; echo TILLYOS_BLESS_STATUS=$?; depthchargectl list; \
         update-initramfs -u -k {release}; echo TILLYOS_UPDATE_STATUS=$?; depthchargectl list'"
    );
    let append = format!(
        "console=ttyAMA0 root=UUID={root_uuid} ro cros_secure kern_guid={current} \
         systemd.run=\"{script}\" \
         systemd.run_success_action=poweroff systemd.run_failure_action=poweroff"
    );
    let console = dir.join("console.log");
    let result = qemu(UPDATE_TIMEOUT)
        .arg("-kernel")
        .arg(&vmlinuz)
        .arg("-initrd")
        .arg(&initrd)
        .arg("-append")
        .arg(&append)
        .arg("-drive")
        .arg(drive_options("if=virtio", &image))
        .args(["-nic", "none"])
        .stdout_to(&console);
    let after = slots(&image)?;
    write(
        &dir.join("result.txt"),
        format!(
            "release={release} root={root_uuid} current={current}\nqemu={}\nbefore={before:?}\nafter={after:?}\n",
            status_text(&result)
        ),
    )?;
    let log = fs::read(&console).at(&console)?;
    let fail = |what: &str| Error::invalid(format!("{what}; inspect {}", console.display()));
    result.map_err(|e| fail(&format!("emulated boot failed: {e}")))?;
    check_update(&log, &before, &after).map_err(|e| fail(&e.to_string()))
}

fn check_update(log: &[u8], before: &[Slot], after: &[Slot]) -> Result<()> {
    ensure(contains(log, b"TILLYOS_BLESS_ENABLED"), || {
        "depthcharge-tools.service (boot success marking) is not enabled".into()
    })?;
    ensure(contains(log, b"TILLYOS_BLESS_STATUS=0"), || {
        "depthchargectl bless failed".into()
    })?;
    ensure(contains(log, b"TILLYOS_UPDATE_STATUS=0"), || {
        "update-initramfs or the depthcharge-tools hook failed".into()
    })?;
    ensure(after[0].sha256 == before[0].sha256, || {
        "booted slot 1 was overwritten".into()
    })?;
    ensure(after[1].sha256 != before[1].sha256, || {
        "update did not write slot 2".into()
    })?;
    ensure(!after[1].successful && after[1].tries == 1, || {
        "updated slot is not a one-shot unverified try".into()
    })?;
    ensure(after[1].priority > after[0].priority, || {
        "updated slot is not preferred over the fallback".into()
    })?;
    ensure(after[0].successful, || {
        "fallback slot 1 is not marked successful".into()
    })
}

fn file_nonempty(path: &Path) -> bool {
    fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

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
    fn silent_connection_does_not_block_preseed() -> std::io::Result<()> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let address = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let helper = serve_preseed(listener, b"test preseed".to_vec(), stop.clone())
            .map_err(std::io::Error::other)?;
        let result = (|| {
            let _silent = TcpStream::connect(address)?;
            let mut client = TcpStream::connect(address)?;
            client.set_read_timeout(Some(Duration::from_secs(5)))?;
            client.write_all(b"GET /preseed.cfg HTTP/1.0\r\n\r\n")?;
            let mut response = String::new();
            client.read_to_string(&mut response)?;
            Ok::<_, std::io::Error>(response)
        })();
        stop.store(true, Ordering::Relaxed);
        join(helper).map_err(std::io::Error::other)?;
        assert!(result?.ends_with("\r\n\r\ntest preseed"));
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

    #[test]
    fn append_keeps_signed_parameters_and_puts_test_ones_before_separator() -> Result<()> {
        let signed = "console=tty0 kern_guid=%U --- quiet";
        let append = installer_append(signed, "ABCD")?;
        assert_eq!(
            append,
            format!(
                "console=tty0 kern_guid=ABCD console=ttyAMA0 auto=true priority=critical \
                 url=http://{GUEST_HTTP}:{GUEST_HTTP_PORT}/preseed.cfg \
                 netcfg/get_nameservers={GUEST_DNS} netcfg/get_hostname={GUEST_HOSTNAME} netcfg/get_domain={GUEST_DOMAIN} \
                 log_host=10.0.2.2 \
                 log_port={DEFAULT_SYSLOG_PORT} cros_secure --- quiet"
            )
        );
        assert!(installer_append("console=tty0 --- quiet", "ABCD").is_err());
        assert!(installer_append_with_syslog(signed, "ABCD", 40551)?.contains("log_port=40551 "));
        Ok(())
    }

    fn slot(successful: bool, priority: u64, tries: u64, sha: &str) -> Slot {
        Slot {
            successful,
            priority,
            tries,
            sha256: sha.into(),
        }
    }

    #[test]
    fn update_requires_bless_one_shot_try_and_successful_fallback() {
        let log = b"TILLYOS_BLESS_ENABLED\nTILLYOS_BLESS_STATUS=0\nTILLYOS_UPDATE_STATUS=0\n";
        let before = [slot(false, 1, 1, "a"), slot(false, 0, 0, "b")];
        let good = [slot(true, 1, 1, "a"), slot(false, 2, 1, "c")];
        assert!(check_update(log, &before, &good).is_ok());
        // The b5cb20a emulation result: bless never ran, slot 1 not successful.
        let unblessed = [slot(false, 1, 1, "a"), slot(false, 2, 1, "c")];
        assert!(check_update(log, &before, &unblessed).is_err());
        assert!(check_update(b"TILLYOS_UPDATE_STATUS=0", &before, &good).is_err());
        let overwritten = [slot(true, 1, 1, "x"), slot(false, 2, 1, "c")];
        assert!(check_update(log, &before, &overwritten).is_err());
        let not_preferred = [slot(true, 3, 1, "a"), slot(false, 2, 1, "c")];
        assert!(check_update(log, &before, &not_preferred).is_err());
    }
}
