use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{path_occupied, read, read_text};
use tillyos::process::Cmd;

const REPOSITORY: &str = "/srv/tillyos-magneton-test";
const SOURCE: &str = "/etc/apt/sources.list.d/tillyos-magneton-test.list";
const DROPIN: &str =
    "/etc/systemd/system/depthcharge-tools.service.d/90-tillyos-test-rollback.conf";

pub(crate) fn run(args: &[&str]) -> Result<String> {
    let [action, abi, rest @ ..] = args else {
        return Err(Error::invalid("Expected device action and kernel ABI"));
    };
    ensure(super::magneton::safe_token(abi, b".+-"), || {
        "Invalid kernel ABI".into()
    })?;
    ensure(
        read(Path::new("/proc/device-tree/compatible"))?
            .split(|&byte| byte == 0)
            .any(|value| value == b"google,steelix"),
        || "The device is not a Magneton".into(),
    )?;
    let cmdline = read_text(Path::new("/proc/cmdline"))?;
    let guid = cmdline
        .split_whitespace()
        .find_map(|value| value.strip_prefix("kern_guid="))
        .filter(|value| super::magneton::safe_token(value, b"-"))
        .ok_or_else(|| Error::invalid("Missing or invalid boot partition GUID"))?;
    let link = Path::new("/dev/disk/by-partuuid").join(guid);
    let slot = fs::canonicalize(&link).at(&link)?;
    ensure(
        fs::metadata(&slot).at(&slot)?.file_type().is_block_device(),
        || "Boot slot is not a block device".into(),
    )?;
    let slot = slot
        .to_str()
        .ok_or_else(|| Error::invalid("Invalid boot slot path"))?;

    match (*action, rest) {
        ("preflight", []) => {
            check_tools()?;
            Ok(String::new())
        }
        ("prepare", [archive, version]) => prepare(abi, slot, Path::new(archive), version),
        ("health", []) => {
            health(abi)?;
            Ok(format!(
                "{}\n{}\nboot_slot={slot}",
                Cmd::new("dkms").args(["status", "-k", abi]).text()?,
                slots()?
            ))
        }
        ("slot", []) => Ok(format!("{}\nboot_slot={slot}", slots()?)),
        ("arm-rollback", [previous]) => {
            ensure(*previous != slot, || {
                "The previous slot is the active slot".into()
            })?;
            verify_fallback(previous)?;
            let path = Path::new(DROPIN);
            fs::create_dir_all(
                path.parent()
                    .ok_or_else(|| Error::invalid("Invalid systemd drop-in path"))?,
            )
            .at(path)?;
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .at(path)?;
            writeln!(file, "[Unit]\nConditionKernelCommandLine=!kern_guid={guid}").at(path)?;
            daemon_reload()?;
            Cmd::new("depthchargectl")
                .args(["bless", "--oneshot", slot])
                .run()?;
            slots()
        }
        ("clear-rollback", []) => {
            remove_file(Path::new(DROPIN))?;
            daemon_reload()?;
            Ok(String::new())
        }
        ("recover", [previous]) => {
            verify_fallback(previous)?;
            Cmd::new("depthchargectl").args(["bless", previous]).run()?;
            Ok(String::new())
        }
        _ => Err(Error::invalid(
            "Unknown Magneton device action or arguments",
        )),
    }
}

fn slots() -> Result<String> {
    Cmd::new("depthchargectl").arg("list").text()
}

fn slot_rows(output: &str) -> impl Iterator<Item = (u32, u32, u32, &str)> {
    output.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        Some((
            fields.next()?.parse().ok()?,
            fields.next()?.parse().ok()?,
            fields.next()?.parse().ok()?,
            fields.next()?,
        ))
    })
}

fn verify_fallback(path: &str) -> Result<()> {
    ensure(
        slot_rows(&slots()?)
            .any(|(success, priority, _, slot)| success == 1 && priority > 0 && slot == path),
        || format!("Expected a blessed fallback slot at {path}"),
    )
}

fn daemon_reload() -> Result<()> {
    Cmd::new("systemctl").arg("daemon-reload").run()
}

fn remove_file(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result.at(path),
    }
}

fn check_tools() -> Result<()> {
    for (program, package) in [
        ("eglinfo", "mesa-utils"),
        ("v4l2-ctl", "v4l-utils"),
        ("wpctl", "wireplumber"),
        ("pw-play", "pipewire-bin"),
        ("pw-record", "pipewire-bin"),
    ] {
        ensure(
            Cmd::new("sh")
                .args(["-c", "command -v \"$1\"", "tillyos", program])
                .run()
                .is_ok(),
            || format!("The Magneton test needs {program}. Install {package} on the test device."),
        )?;
    }
    Ok(())
}

fn prepare(abi: &str, slot: &str, archive: &Path, version: &str) -> Result<String> {
    ensure(super::magneton::safe_token(version, b".+~-"), || {
        "Invalid package version".into()
    })?;
    let repository = Path::new(REPOSITORY);
    let source = Path::new(SOURCE);
    ensure(!path_occupied(source)?, || {
        format!("{SOURCE} already exists")
    })?;
    fs::create_dir(repository).at(repository)?;
    let mut created_source = false;
    let prepared = (|| {
        Cmd::new("tar")
            .arg("-xf")
            .arg(archive)
            .args(["-C", REPOSITORY])
            .run()?;
        Cmd::new("chmod").args(["-R", "a+rX", REPOSITORY]).run()?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(source)
            .at(source)?;
        created_source = true;
        writeln!(
            file,
            "deb [signed-by={REPOSITORY}/tillyos-archive-keyring.asc] file:{REPOSITORY} trixie main"
        )
        .at(source)?;
        let apt = || Cmd::new("apt-get").env("DEBIAN_FRONTEND", "noninteractive");
        apt()
            .args(["-o", "APT::Update::Error-Mode=any", "update"])
            .stream()?;
        let dpkg = || Cmd::new("dpkg-query");
        let install = apt()
            .args(["-y", "install"])
            .arg(format!("tillyos-kernel-magneton={version}"));
        let install = if dpkg()
            .args(["-W", "-f=${db:Status-Abbrev}", "tillyos-kernel-magneton"])
            .text()
            .is_ok_and(|status| status.starts_with("ii"))
        {
            install
        } else {
            install.args([
                "linux-base-arm64-",
                "linux-image-arm64-",
                "linux-modules-arm64-",
                "linux-headers-arm64-",
            ])
        };
        install.stream()?;
        ensure(
            dpkg()
                .args(["-W", "-f=${Version}", "tillyos-kernel-magneton"])
                .text()?
                .trim()
                == version,
            || format!("Expected installed kernel metapackage version {version}"),
        )?;
        remove_file(Path::new("/etc/apt/preferences.d/tillyos-kernel-backports"))?;
        Cmd::new("depthchargectl").args(["write", abi]).stream()?;
        let output = slots()?;
        ensure(
            slot_rows(&output).any(|(success, _, _, path)| success == 1 && path == slot)
                && slot_rows(&output).any(|(success, priority, tries, path)| {
                    success == 0 && priority > 0 && tries == 1 && path != slot
                }),
            || format!("Expected a blessed fallback and a one-try trial slot\n{output}"),
        )?;
        Ok(format!("{output}\nprevious_slot={slot}"))
    })();
    let unset = if created_source {
        remove_file(source)
    } else {
        Ok(())
    };
    let removed = fs::remove_dir_all(repository).at(repository);
    let message = prepared?;
    unset?;
    removed?;
    Ok(message)
}

fn files(directory: &str) -> Result<Vec<PathBuf>> {
    let path = Path::new(directory);
    fs::read_dir(path)
        .at(path)?
        .map(|entry| entry.map(|entry| entry.path()).at(path))
        .collect()
}

fn check(condition: bool, subject: &str) -> Result<()> {
    ensure(condition, || {
        format!("Magneton health check failed for {subject}")
    })
}

fn health(abi: &str) -> Result<()> {
    let text = |path: &str| read_text(Path::new(path));
    check(
        Cmd::new("uname").arg("-r").text()?.trim() == abi,
        "running kernel ABI",
    )?;
    let input = text("/proc/bus/input/devices")?;
    check(
        input.lines().any(|line| line == "N: Name=\"cros_ec\""),
        "built-in keyboard",
    )?;
    check(input.contains("Name=\"Synaptics TM3553-003\""), "touchpad")?;
    check(
        text("/proc/asound/cards")?.contains("sof-mt8186_rt10"),
        "audio card",
    )?;
    let pcm = text("/proc/asound/pcm")?;
    for direction in ["playback", "capture"] {
        check(
            pcm.lines()
                .any(|line| line.starts_with("00-") && line.contains(direction)),
            direction,
        )?;
    }
    for policy in ["policy0", "policy6"] {
        check(
            text(&format!(
                "/sys/devices/system/cpu/cpufreq/{policy}/scaling_driver"
            ))?
            .trim()
                == "mtk-cpufreq",
            policy,
        )?;
    }
    let driver = Path::new("/sys/class/net/wlan0/device/driver");
    check(
        text("/sys/class/net/wlan0/operstate")?.trim() == "up"
            && fs::read_link(driver)
                .at(driver)?
                .file_name()
                .is_some_and(|name| name == "mt7921s"),
        "WLAN",
    )?;
    check(
        Path::new("/sys/bus/platform/drivers/mtk-svs/1100bc00.svs").is_symlink(),
        "SVS driver",
    )?;
    for part in [
        "module/ite_it6505",
        "module/snd_soc_mtk_common",
        "module/mtk_svs",
        "class/bluetooth/hci0",
        "class/tpm/tpm0",
    ] {
        check(Path::new("/sys").join(part).is_dir(), part)?;
    }
    check(
        files("/sys/class/drm")?.iter().any(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains("-eDP-"))
                && read_text(&path.join("status")).is_ok_and(|status| status.trim() == "connected")
        }),
        "internal display",
    )?;
    check(
        fs::metadata("/dev/dri/renderD128")
            .at(Path::new("/dev/dri/renderD128"))?
            .file_type()
            .is_char_device(),
        "render node",
    )?;
    let egl = Cmd::new("timeout")
        .args(["--kill-after=2s", "10s", "eglinfo", "-B"])
        .capture()?;
    let renderers = String::from_utf8_lossy(&egl.stdout);
    check(
        renderers.lines().any(|line| {
            line.split_once("Mali-G52")
                .is_some_and(|(_, rest)| rest.contains("Panfrost"))
        }),
        "Panfrost",
    )?;
    check(
        files("/sys/class/power_supply")?
            .iter()
            .any(|path| read_text(&path.join("type")).is_ok_and(|kind| kind.trim() == "Battery")),
        "battery",
    )?;
    check(
        Cmd::new("findmnt")
            .args(["-n", "-o", "FSTYPE", "/"])
            .text()?
            .trim()
            == "ext4",
        "root filesystem",
    )?;
    for path in files("/sys/class/video4linux")? {
        if !read_text(&path.join("name")).is_ok_and(|name| name.contains("Integrated RGB Camera")) {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        let device = Path::new("/dev").join(name);
        let v4l = || Cmd::new("v4l2-ctl").arg("-d").arg(&device);
        if v4l()
            .arg("--list-formats")
            .text()
            .is_ok_and(|list| list.contains("'MJPG'"))
        {
            v4l()
                .args([
                    "--set-fmt-video=width=640,height=480,pixelformat=MJPG",
                    "--stream-mmap=4",
                    "--stream-count=20",
                    "--stream-to=/dev/null",
                ])
                .text_within(Duration::from_secs(12))?;
            return Ok(());
        }
    }
    Err(Error::invalid("No integrated camera with MJPG support"))
}
