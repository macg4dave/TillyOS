//! Debian Installer overlay policy and hook behaviour. Hooks run under sh/bash
//! with every device-touching command mocked; no real disks are involved.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;

use tillyos::fsutil::{TempDir, read_text, write};
use tillyos::repo::Repo;
use tillyos::{Error, Result};

fn repo() -> Repo {
    Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn overlay_file(relative: &str) -> Result<String> {
    read_text(&repo().overlay().join(relative))
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn mkdirs(root: &Path, dirs: &[&str]) -> Result<()> {
    for dir in dirs {
        let path = root.join(dir);
        fs::create_dir_all(&path).map_err(io(&path))?;
    }
    Ok(())
}

/// Run `script` with `shell -c`; returns (exit code, stderr).
fn run(shell: &str, script: &str, envs: &[(&str, String)]) -> Result<(i32, String)> {
    let output = Command::new(shell)
        .arg("-c")
        .arg(script)
        .envs(envs.iter().map(|(k, v)| (*k, v.as_str())))
        .output()
        .map_err(io(Path::new(shell)))?;
    Ok((
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

#[test]
fn preseed_has_no_account_disk_or_confirmation_answers() -> Result<()> {
    let preseed = overlay_file("preseed.cfg")?;
    for forbidden in [
        "passwd/",
        "user-setup/",
        "partman-auto/disk",
        "partman/confirm",
        "preseed/late_command",
        "autologin",
    ] {
        assert!(!preseed.contains(forbidden), "preseed contains {forbidden}");
    }
    assert_eq!(preseed.matches("method{ cros }").count(), 2);
    // One swap partition, up to 8 GiB, after the root partition.
    assert_eq!(preseed.matches("method{ swap }").count(), 1);
    let recipe = preseed
        .lines()
        .find_map(|line| line.strip_prefix("d-i partman-auto/expert_recipe string "))
        .ok_or_else(|| Error::invalid("no tillyos recipe"))?;
    assert!(
        recipe.ends_with(
            "mountpoint{ / } . 1024 8590 8590 linux-swap $primary{ } method{ swap } format{ } ."
        ),
        "{recipe}"
    );
    repo().firmware_lock()?;
    repo().cursor_lock()?;
    // Audio defects are fixed in place, never hidden behind a module block.
    assert!(!repo().overlay().join("etc/modprobe.d").exists());
    Ok(())
}

#[test]
fn overlay_does_not_replace_usrmerge_symlinks() {
    for name in ["lib", "bin", "sbin"] {
        assert!(
            !repo().overlay().join(name).exists(),
            "overlay/{name} would break usrmerge"
        );
    }
}

/// Fake /dev, /sys and /proc under `root`: disk sda with `parts`, disk sdb with sdb1.
#[test]
fn packages_hook_installs_every_staged_tillyos_package() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/07tillyos-packages.sh")?;
    for (case, expected) in [("ok", 0), ("apt-fails", 9), ("none-staged", 1)] {
        let dir = TempDir::new("tillyos-packages-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/tmp", "tillyos-packages", "bin"])?;
        if case != "none-staged" {
            for name in ["tillyos-branding_1_all.deb", "tillyos-settings_1_arm64.deb"] {
                write(&root.join("tillyos-packages").join(name), name)?;
            }
        }
        // apt-install gets both packages as target paths with their content.
        let apt = root.join("bin/apt-install");
        write(
            &apt,
            "#!/bin/sh\ntest \"$#\" -eq 2 || exit 100\nfor deb; do\n  \
             case \"$deb\" in /tmp/tillyos-packages.*/*.deb) ;; *) exit 101 ;; esac\n  \
             test \"$(cat \"$TEST_ROOT/target$deb\")\" = \"$(basename \"$deb\")\" || exit 102\n\
             done\nexit \"$TEST_APT_STATUS\"\n",
        )?;
        fs::set_permissions(&apt, fs::Permissions::from_mode(0o755)).map_err(io(&apt))?;
        let r = root.display().to_string();
        let script = original
            .replace("/target", &format!("{r}/target"))
            .replace("/tillyos-packages/", &format!("{r}/tillyos-packages/"));
        let path = format!("{r}/bin:{}", std::env::var("PATH").unwrap_or_default());
        let (code, stderr) = run(
            "sh",
            &script,
            &[
                ("PATH", path),
                ("TEST_ROOT", r.clone()),
                (
                    "TEST_APT_STATUS",
                    if case == "apt-fails" { "9" } else { "0" }.into(),
                ),
            ],
        )?;
        assert_eq!(code, expected, "{case}: {stderr}");
        let leftovers = fs::read_dir(root.join("target/tmp"))
            .map_err(io(root))?
            .count();
        assert_eq!(
            leftovers, 0,
            "{case}: temporary package copies left in target"
        );
    }
    Ok(())
}

/// ShellMate comes from the TillyOS archive after its source is installed;
/// an unreachable archive is logged, never fatal.
#[test]
fn shellmate_hook_installs_from_the_medium_and_never_fails_the_installation() -> Result<()> {
    let script = overlay_file("usr/lib/finish-install.d/08tillyos-shellmate.sh")?;
    for (case, update, install, calls) in [
        (
            "ok",
            0,
            0,
            "log-output -t tillyos in-target apt-get update\napt-install shellmate\n",
        ),
        (
            "offline",
            100,
            0,
            "log-output -t tillyos in-target apt-get update\nlogger -t tillyos APT sources unreachable; installing shellmate from the medium\napt-install shellmate\n",
        ),
        (
            "install-fails",
            0,
            100,
            "log-output -t tillyos in-target apt-get update\napt-install shellmate\nlogger -t tillyos shellmate was not installed; later: sudo apt install shellmate\n",
        ),
    ] {
        let dir = TempDir::new("tillyos-shellmate-hook-")?;
        let root = dir.path();
        mkdirs(root, &["bin"])?;
        for (name, status) in [
            ("log-output", update.to_string()),
            ("apt-install", install.to_string()),
            ("logger", "0".into()),
        ] {
            let path = root.join("bin").join(name);
            write(
                &path,
                format!("#!/bin/sh\necho \"{name} $*\" >>\"$TEST_ROOT/calls\"\nexit {status}\n"),
            )?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(io(&path))?;
        }
        let r = root.display().to_string();
        let path = format!("{r}/bin:{}", std::env::var("PATH").unwrap_or_default());
        let (code, stderr) = run("sh", &script, &[("PATH", path), ("TEST_ROOT", r)])?;
        assert_eq!(code, 0, "{case}: {stderr}");
        assert_eq!(read_text(&root.join("calls"))?, calls, "{case}");
    }
    Ok(())
}

fn fake_system(root: &Path, parts: &[&str], cmdline: &str) -> Result<()> {
    mkdirs(
        root,
        &[
            "dev",
            "sys/class/block",
            "sys/block",
            "proc",
            "run",
            "var/log",
        ],
    )?;
    let mut devices = vec![("sda", None), ("sdb", None), ("sdb1", Some("sdb"))];
    devices.extend(parts.iter().map(|p| (*p, Some("sda"))));
    for (name, parent) in devices {
        let target = match parent {
            Some(disk) => root.join("devices/block").join(disk).join(name),
            None => root.join("devices/block").join(name),
        };
        fs::create_dir_all(&target).map_err(io(&target))?;
        if parent.is_some() {
            write(&target.join("partition"), b"1")?;
        }
        write(&root.join("dev").join(name), b"")?;
        let link = root.join("sys/class/block").join(name);
        symlink(&target, &link).map_err(io(&link))?;
        if parent.is_none() {
            let link = root.join("sys/block").join(name);
            symlink(&target, &link).map_err(io(&link))?;
        }
    }
    write(&root.join("proc/cmdline"), cmdline)
}

/// Inline the shared medium helper and move absolute paths under `root`.
fn localise(script: &str, root: &Path) -> Result<String> {
    let helper = overlay_file("usr/lib/tillyos/medium.sh")?;
    let r = root.display().to_string();
    let mut out = script.replace(". /usr/lib/tillyos/medium.sh", &helper);
    for prefix in ["/proc/", "/sys/", "/dev/", "/run/", "/var/log/"] {
        out = out.replace(prefix, &format!("{r}{prefix}"));
    }
    Ok(out)
}

/// Mocks for every command that could write to a device.
const MOCKS: &str = r#"set -eu
function [ { if [[ $1 == -b ]]; then test -f "$2"; else builtin [ "$@"; fi; }
udevadm() { :; }
logger() { :; }
blkid() {
    if [[ $2 == LABEL=TILLYOSLOG ]]; then printf '%s\n' "$LABELLED"; return 0; fi
    if [[ $CASE == probe-failed || $2 != PARTUUID=abcdef01-2345-6789-abcd-0123456789ab ]]; then return 2; fi
    printf '%s\n' "$MATCHES"
}
blockdev() { if [[ $1 == --getro ]]; then echo 1; else printf '%s\n' "$2" >>"$LOG"; fi; }
kill() { printf '%s\n' "$*" >>"$LOG.kill"; rm -f "$PIDFILE"; }
mount() { printf '%s\n' "$*" >>"$LOG.mount"; }
umount() { printf '%s\n' "$*" >>"$LOG.umount"; }
dmesg() { echo 'fake kernel log'; }
ps() { echo 'PID USER STAT COMMAND'; }
sync() { :; }
"#;

const GUID: &str = "kern_guid=ABCDEF01-2345-6789-ABCD-0123456789AB";

fn mock_env(root: &Path, case: &str, matches: String) -> Vec<(&'static str, String)> {
    let r = root.display().to_string();
    vec![
        ("CASE", case.into()),
        ("MATCHES", matches),
        ("LABELLED", format!("{r}/dev/sdb1\n{r}/dev/sda3")),
        ("LOG", format!("{r}/writes")),
        ("PIDFILE", format!("{r}/run/tillyos-log.pid")),
    ]
}

#[test]
fn medium_guard_protects_only_the_identified_medium() -> Result<()> {
    let original = overlay_file("usr/lib/partman/init.d/01tillyos-media.sh")?;
    for case in [
        "valid",
        "missing",
        "ambiguous",
        "probe-failed",
        "with-log-writer",
    ] {
        let dir = TempDir::new("tillyos-guard-")?;
        let root = dir.path();
        let cmdline = if case == "missing" {
            "quiet".to_owned()
        } else {
            format!("{GUID} quiet")
        };
        fake_system(root, &["sda1", "sda2"], &cmdline)?;
        let r = root.display().to_string();
        if case == "with-log-writer" {
            write(&root.join("run/tillyos-log.pid"), "4242\n")?;
        }
        write(&root.join("guard.sh"), localise(&original, root)?)?;
        let mut matches = format!("{r}/dev/sda1");
        if case == "ambiguous" {
            matches += &format!("\n{r}/dev/sdb");
        }
        let mut env = mock_env(root, case, matches);
        env.push(("GUARD", format!("{r}/guard.sh")));
        let (code, stderr) = run("bash", &format!("{MOCKS}source \"$GUARD\"\n"), &env)?;
        let ok = matches!(case, "valid" | "with-log-writer");
        assert_eq!(code, if ok { 0 } else { 1 }, "{case}: {stderr}");
        let protected = read_text(&root.join("writes")).unwrap_or_default();
        let expected: Vec<String> = if ok {
            ["sda", "sda1", "sda2"]
                .iter()
                .map(|n| format!("{r}/dev/{n}"))
                .collect()
        } else {
            vec![]
        };
        assert_eq!(protected.lines().collect::<Vec<_>>(), expected, "{case}");
        if ok {
            assert_eq!(
                read_text(&root.join("run/tillyos-install-medium"))?.trim(),
                format!("{r}/dev/sda")
            );
        }
        let killed = read_text(&root.join("writes.kill")).ok();
        if case == "with-log-writer" {
            assert_eq!(
                killed.as_deref(),
                Some("-TERM 4242\n"),
                "log writer not stopped"
            );
        } else {
            assert!(killed.is_none(), "{case}: unexpected kill");
        }
    }
    Ok(())
}

#[test]
fn diagnostic_log_writer_copies_state_to_the_medium_partition_and_stops() -> Result<()> {
    let dir = TempDir::new("tillyos-logwriter-")?;
    let root = dir.path();
    fake_system(
        root,
        &["sda1", "sda2", "sda3"],
        &format!("{GUID} tillyos.log"),
    )?;
    write(&root.join("var/log/syslog"), "fake installer syslog\n")?;
    mkdirs(root, &["sys/module/mtk_sd"])?;
    write(&root.join("proc/uptime"), "12.0 30.0\n")?;
    mkdirs(root, &["proc/123", "proc/456"])?;
    write(
        &root.join("proc/123/status"),
        "Name:\tmodprobe\nState:\tD (disk sleep)\n",
    )?;
    write(&root.join("proc/123/comm"), "modprobe\n")?;
    write(&root.join("proc/123/stack"), "[<0>] fake_probe+0x10\n")?;
    write(
        &root.join("proc/456/status"),
        "Name:\tsh\nState:\tS (sleeping)\n",
    )?;
    let script = localise(&overlay_file("usr/lib/tillyos/diagnostic-log.sh")?, root)?;
    write(&root.join("writer.sh"), script)?;
    let r = root.display().to_string();
    let mut env = mock_env(root, "valid", format!("{r}/dev/sda1"));
    env.push(("WRITER", format!("{r}/writer.sh")));
    env.push(("DONE", format!("{r}/run/tillyos-log/boot-1/uptime.txt")));
    // Start the writer, wait for its first snapshot, then stop it as the guard does.
    let harness = format!(
        "{MOCKS}unset -f kill\n(source \"$WRITER\") & writer=$!\n\
         for _ in $(seq 1 50); do [ -s \"$DONE\" ] && break; sleep 0.2; done\n\
         kill -TERM \"$writer\"; wait \"$writer\"\n"
    );
    let (code, stderr) = run("bash", &harness, &env)?;
    assert_eq!(code, 0, "{stderr}");
    let boot = root.join("run/tillyos-log/boot-1");
    assert_eq!(
        read_text(&boot.join("syslog.txt"))?,
        "fake installer syslog\n"
    );
    assert!(read_text(&boot.join("dmesg.txt"))?.contains("fake kernel log"));
    assert_eq!(read_text(&boot.join("modules.txt"))?, "mtk_sd\n");
    let blocked = read_text(&boot.join("blocked.txt"))?;
    assert!(
        blocked.contains("== 123 modprobe") && blocked.contains("fake_probe"),
        "{blocked}"
    );
    assert!(
        !blocked.contains("456"),
        "sleeping process reported as blocked"
    );
    assert!(read_text(&root.join("run/tillyos-log/README.TXT"))?.contains("boot-N"));
    // Only the medium's partition is used, never another disk's TILLYOSLOG.
    let mounted = read_text(&root.join("writes.mount"))?;
    assert!(
        mounted.contains(&format!("{r}/dev/sda3")) && !mounted.contains("sdb1"),
        "{mounted}"
    );
    assert!(
        read_text(&root.join("writes.umount")).is_ok(),
        "not unmounted"
    );
    assert!(
        !root.join("run/tillyos-log.pid").exists(),
        "pid file left behind"
    );
    Ok(())
}

#[test]
fn log_writer_never_writes_after_the_medium_is_protected() -> Result<()> {
    let dir = TempDir::new("tillyos-logwriter-")?;
    let root = dir.path();
    fake_system(
        root,
        &["sda1", "sda2", "sda3"],
        &format!("{GUID} tillyos.log"),
    )?;
    write(&root.join("run/tillyos-install-medium"), "/dev/sda\n")?;
    let script = localise(&overlay_file("usr/lib/tillyos/diagnostic-log.sh")?, root)?;
    write(&root.join("writer.sh"), script)?;
    let r = root.display().to_string();
    let mut env = mock_env(root, "valid", format!("{r}/dev/sda1"));
    env.push(("WRITER", format!("{r}/writer.sh")));
    let (code, stderr) = run("bash", &format!("{MOCKS}(source \"$WRITER\")\n"), &env)?;
    assert_eq!(code, 0, "{stderr}");
    assert!(
        !root.join("writes.mount").exists(),
        "mounted a protected medium"
    );
    Ok(())
}

#[test]
fn log_writer_starts_only_with_the_diagnostic_parameter() -> Result<()> {
    let hook = overlay_file("usr/lib/debian-installer-startup.d/S12tillyos-log")?;
    for (cmdline, expected) in [("quiet", false), ("console=tty0 tillyos.log ---", true)] {
        let dir = TempDir::new("tillyos-startup-")?;
        let root = dir.path();
        mkdirs(root, &["proc"])?;
        write(&root.join("proc/cmdline"), cmdline)?;
        let marker = root.join("started");
        let fake = root.join("writer.sh");
        write(&fake, format!("#!/bin/sh\ntouch {}\n", marker.display()))?;
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).map_err(io(&fake))?;
        let script = hook
            .replace(
                "/proc/cmdline",
                &root.join("proc/cmdline").display().to_string(),
            )
            .replace(
                "/usr/lib/tillyos/diagnostic-log.sh",
                &fake.display().to_string(),
            );
        // Sourced, as debian-installer-startup does for non-executable hooks.
        let (code, stderr) = run("sh", &format!("{script}\nwait\n"), &[])?;
        assert_eq!(code, 0, "{stderr}");
        assert_eq!(marker.exists(), expected, "{cmdline}");
    }
    Ok(())
}

#[test]
fn partman_discards_only_the_readonly_medium() -> Result<()> {
    let original = overlay_file("usr/lib/partman/init.d/31tillyos-media-hide.sh")?;
    for case in ["valid", "wrong-device", "not-readonly"] {
        let dir = TempDir::new("tillyos-partman-")?;
        let root = dir.path();
        let devices = root.join("devices");
        let medium = devices.join("=dev=sda");
        let target = devices.join("=dev=sdb");
        mkdirs(root, &["devices/=dev=sda", "devices/=dev=sdb"])?;
        write(
            &medium.join("device"),
            if case == "wrong-device" {
                "/dev/sdb"
            } else {
                "/dev/sda"
            },
        )?;
        write(&target.join("device"), "/dev/sdb")?;
        write(&root.join("record"), "/dev/sda\n")?;
        let readonly = if case == "not-readonly" { 0 } else { 1 };
        write(
            &root.join("base.sh"),
            format!(
                "DEVICES={}\n# Real partman-base treats this optional, unset variable as empty.\n\
                 if [ \"$PARTMAN_TEST\" ]; then exit 22; fi\n\
                 open_dialog() {{ printf '%s %s\\n' \"$PWD\" \"$1\" >>{}; }}\n\
                 close_dialog() {{ :; }}\nblockdev() {{ echo {readonly}; }}\n",
                devices.display(),
                root.join("closed").display()
            ),
        )?;
        let script = original
            .replace(
                "/lib/partman/lib/base.sh",
                &root.join("base.sh").display().to_string(),
            )
            .replace(
                "/run/tillyos-install-medium",
                &root.join("record").display().to_string(),
            );
        let (code, stderr) = run("sh", &script, &[])?;
        assert_eq!(
            code,
            if case == "valid" { 0 } else { 1 },
            "{case}: {stderr}"
        );
        assert!(target.exists(), "{case}: other disk discarded");
        assert_eq!(medium.exists(), case != "valid", "{case}");
        let closed = read_text(&root.join("closed")).ok();
        if case == "valid" {
            assert_eq!(
                closed.as_deref().map(str::trim),
                Some(format!("{} CLOSE", medium.display()).as_str())
            );
        } else {
            assert!(closed.is_none(), "{case}: CLOSE sent");
        }
    }
    Ok(())
}

#[test]
fn target_hook_installs_pinned_local_firmware() -> Result<()> {
    let original = overlay_file("usr/lib/post-base-installer.d/05tillyos-firmware.sh")?;
    for fail in [false, true] {
        let dir = TempDir::new("tillyos-target-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/tmp", "firmware", "bin"])?;
        write(
            &root.join("firmware/firmware-mediatek_fixture_all.deb"),
            "pinned package fixture",
        )?;
        let apt = root.join("bin/apt-install");
        write(
            &apt,
            "#!/bin/sh\ncase \"$1\" in /tmp/*/firmware-mediatek.deb) ;; *) exit 100 ;; esac\n\
             test \"$(cat \"$TEST_ROOT/target$1\")\" = 'pinned package fixture' || exit 101\n\
             exit \"$TEST_APT_STATUS\"\n",
        )?;
        fs::set_permissions(&apt, fs::Permissions::from_mode(0o755)).map_err(io(&apt))?;
        let r = root.display().to_string();
        let script = original
            .replace("/target", &format!("{r}/target"))
            .replace("/firmware/", &format!("{r}/firmware/"));
        let path = format!("{r}/bin:{}", std::env::var("PATH").unwrap_or_default());
        let (code, stderr) = run(
            "sh",
            &script,
            &[
                ("PATH", path),
                ("TEST_ROOT", r.clone()),
                ("TEST_APT_STATUS", if fail { "9" } else { "0" }.into()),
            ],
        )?;
        assert_eq!(code, if fail { 9 } else { 0 }, "{stderr}");
        assert!(!root.join("target/etc/modprobe.d").exists());
        let leftovers = fs::read_dir(root.join("target/tmp"))
            .map_err(io(root))?
            .count();
        assert_eq!(leftovers, 0, "temporary firmware copy left in target");
    }
    Ok(())
}

#[test]
fn target_kernel_hook_configures_backports_and_propagates_failures() -> Result<()> {
    let original = overlay_file("usr/lib/post-base-installer.d/07tillyos-kernel.sh")?;
    // A base system from the DVD medium (file: or cdrom:) gets only the pin;
    // its kernel comes from the medium and finish-install adds backports.
    for (mirror, apt_status, expected) in [
        ("https://deb.debian.org/debian", 0, 0),
        ("http://mirror.example/debian", 9, 9),
        ("file:///cdrom/", 0, 0),
        ("", 0, 0),
    ] {
        let dir = TempDir::new("tillyos-kernel-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/etc/apt"])?;
        write(
            &root.join("target/etc/apt/sources.list"),
            format!(
                "# ignored\ndeb-src https://source.example/debian trixie main\ndeb {mirror} trixie main\n"
            ),
        )?;
        let r = root.display().to_string();
        let script = original.replace("/target", &format!("{r}/target")).replace(
            "/usr/share/tillyos/kernel-backports.pref",
            &repo()
                .overlay()
                .join("usr/share/tillyos/kernel-backports.pref")
                .display()
                .to_string(),
        );
        let script = script
            .replace("log-output", "log_output")
            .replace("in-target", "in_target");
        let harness = format!(
            "logger() {{ :; }}\nlog_output() {{ test \"$1 $2\" = '-t tillyos' || return 88; shift 2; \"$@\"; }}\n\
             in_target() {{ test \"$*\" = 'apt-get update' || return 89; echo update >\"$RECORD\"; return {apt_status}; }}\n{script}"
        );
        let (code, stderr) = run("sh", &harness, &[("RECORD", format!("{r}/updated"))])?;
        assert_eq!(code, expected, "{mirror}: {stderr}");
        let network = mirror.starts_with("http");
        assert_eq!(root.join("updated").exists(), network);
        assert_eq!(
            read_text(&root.join("target/etc/apt/preferences.d/tillyos-kernel-backports"))?,
            overlay_file("usr/share/tillyos/kernel-backports.pref")?
        );
        let sources = root.join("target/etc/apt/sources.list.d/tillyos-kernel-backports.sources");
        assert_eq!(sources.exists(), network, "{mirror}");
        if network {
            let source = read_text(&sources)?;
            assert!(source.contains(&format!("URIs: {mirror}\n")));
            assert!(source.contains("Suites: trixie-backports\n"));
        }
    }
    Ok(())
}

#[test]
fn finish_hook_adds_backports_on_the_configured_mirror_once() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/06tillyos-backports.sh")?;
    for (sources_list, expected) in [
        // Offline: only the medium; Debian's default mirror is used.
        (
            "deb cdrom:[TillyOS]/ trixie main\n",
            "https://deb.debian.org/debian/",
        ),
        (
            "deb http://security.debian.org/debian-security trixie-security main\n\
             deb http://mirror.example/debian/ trixie main\n",
            "http://mirror.example/debian/",
        ),
    ] {
        let dir = TempDir::new("tillyos-backports-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/etc/apt"])?;
        write(&root.join("target/etc/apt/sources.list"), sources_list)?;
        let r = root.display().to_string();
        let script = format!(
            "logger() {{ :; }}\n{}",
            original.replace("/target", &format!("{r}/target"))
        );
        let (code, stderr) = run("sh", &script, &[])?;
        assert_eq!(code, 0, "{stderr}");
        let sources = root.join("target/etc/apt/sources.list.d/tillyos-kernel-backports.sources");
        let source = read_text(&sources)?;
        assert!(source.contains(&format!("URIs: {expected}\n")), "{source}");
        assert!(source.contains("Suites: trixie-backports\n"));
        // An existing source (added by the network path) is kept as it is.
        write(&sources, "kept\n")?;
        let (code, stderr) = run("sh", &script, &[])?;
        assert_eq!(code, 0, "{stderr}");
        assert_eq!(read_text(&sources)?, "kept\n");
    }
    Ok(())
}

#[test]
fn target_gets_steelix_override_and_installed_kernel_command_line() -> Result<()> {
    let source = repo()
        .overlay()
        .join("usr/share/tillyos/depthcharge-tools-steelix.conf");
    let config = read_text(&source)?;
    // Upstream depthcharge-tools dd3839ec011b; Magneton DTBs declare google,steelix-sku39321x.
    let mut section = None;
    let mut value = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            section = Some(line);
        } else if let Some(v) = line.strip_prefix("dt-compatible") {
            value = Some((section, v.trim_start_matches([' ', '=']).trim()));
        }
    }
    assert_eq!(
        value,
        Some((
            Some("[boards/arm64/mt8186/corsola/steelix]"),
            "google,steelix"
        ))
    );
    let hook = overlay_file("usr/lib/post-base-installer.d/06tillyos-depthcharge.sh")?;
    let dir = TempDir::new("tillyos-steelix-")?;
    let r = dir.path().display().to_string();
    let parent = source.parent().ok_or_else(|| Error::invalid("no parent"))?;
    let script = hook
        .replace("/target/", &format!("{r}/target/"))
        .replace("/usr/share/tillyos/", &format!("{}/", parent.display()));
    let (code, stderr) = run("sh", &script, &[])?;
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        read_text(
            &dir.path()
                .join("target/etc/depthcharge-tools/config.d/tillyos-steelix")
        )?,
        config
    );
    let cmdline = read_text(&dir.path().join("target/etc/kernel/cmdline"))?;
    assert_eq!(
        cmdline.split_whitespace().collect::<Vec<_>>(),
        ["console=tty0", "quiet"]
    );
    Ok(())
}

#[test]
fn keyboard_hook_copies_the_installer_rule_and_rejects_a_missing_source() -> Result<()> {
    let rule = "etc/udev/rules.d/99-magneton-function-keys.rules";
    let original = overlay_file("usr/lib/post-base-installer.d/09tillyos-keyboard.sh")?;
    let dir = TempDir::new("tillyos-keyboard-hook-")?;
    let root = dir.path();
    let source = root.join("installer").join(rule);
    mkdirs(root, &["installer/etc/udev/rules.d"])?;
    let expected = overlay_file(rule)?;
    write(&source, &expected)?;
    let script = original
        .replace("/target", &format!("{}/target", root.display()))
        .replace("\"$rule\"", "\"$TEST_RULE_SOURCE\"");
    let env = [("TEST_RULE_SOURCE", source.display().to_string())];
    for _ in 0..2 {
        let (status, stderr) = run("sh", &script, &env)?;
        assert_eq!(status, 0, "{stderr}");
        assert_eq!(read_text(&root.join("target").join(rule))?, expected);
    }
    fs::remove_file(&source).map_err(io(&source))?;
    let (status, stderr) = run("sh", &script, &env)?;
    assert_ne!(status, 0, "hook accepted a missing rule");
    assert!(
        stderr.contains("99-magneton-function-keys.rules"),
        "{stderr}"
    );
    Ok(())
}

#[test]
fn cpufreq_hook_installs_the_module_load_policy_and_rejects_a_missing_source() -> Result<()> {
    let policy = "usr/share/tillyos/modules-load.d/magneton-cpufreq.conf";
    let installed = "target/etc/modules-load.d/tillyos-magneton-cpufreq.conf";
    let original = overlay_file("usr/lib/post-base-installer.d/10tillyos-cpufreq.sh")?;
    let expected = overlay_file(policy)?;
    assert_eq!(
        expected
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .collect::<Vec<_>>(),
        ["mediatek-cpufreq"]
    );
    let dir = TempDir::new("tillyos-cpufreq-hook-")?;
    let root = dir.path();
    let source = root.join("installer").join(policy);
    mkdirs(root, &["installer/usr/share/tillyos/modules-load.d"])?;
    write(&source, &expected)?;
    let script = original
        .replace("/target", &format!("{}/target", root.display()))
        .replace(
            "/usr/share/tillyos/",
            &format!("{}/installer/usr/share/tillyos/", root.display()),
        );
    for _ in 0..2 {
        let (status, stderr) = run("sh", &script, &[])?;
        assert_eq!(status, 0, "{stderr}");
        assert_eq!(read_text(&root.join(installed))?, expected);
    }
    fs::remove_file(&source).map_err(io(&source))?;
    let (status, stderr) = run("sh", &script, &[])?;
    assert_ne!(status, 0, "hook accepted a missing policy file");
    assert!(stderr.contains("magneton-cpufreq.conf"), "{stderr}");
    Ok(())
}

#[test]
fn sleep_hook_selects_s2idle_and_requires_the_ec_timeout_unit() -> Result<()> {
    let unit = "tillyos-cros-ec-sleep-timeout.service";
    let conf = overlay_file("usr/share/tillyos/sleep/magneton-sleep.conf")?;
    let service = overlay_file(&format!("usr/share/tillyos/sleep/{unit}"))?;
    let settings = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(settings(&conf), ["[Sleep]", "MemorySleepMode=s2idle"]);
    // 65535 is EC_HOST_SLEEP_TIMEOUT_INFINITE; the unit must run before the
    // suspend it protects.
    assert!(service.contains("Before=systemd-suspend.service"));
    assert!(service.contains(
        "ExecStart=/bin/sh -c 'echo 65535 > /sys/kernel/debug/cros_ec/suspend_timeout_ms'"
    ));
    let original = overlay_file("usr/lib/post-base-installer.d/12tillyos-sleep.sh")?;
    let dir = TempDir::new("tillyos-sleep-hook-")?;
    let root = dir.path();
    let share = root.join("installer/usr/share/tillyos/sleep");
    mkdirs(root, &["installer/usr/share/tillyos/sleep"])?;
    write(&share.join("magneton-sleep.conf"), &conf)?;
    write(&share.join(unit), &service)?;
    let script = original
        .replace("/target", &format!("{}/target", root.display()))
        .replace(
            "/usr/share/tillyos/",
            &format!("{}/installer/usr/share/tillyos/", root.display()),
        );
    let system = root.join("target/etc/systemd/system");
    let link = system.join("systemd-suspend.service.requires").join(unit);
    // A fresh target and a rerun.
    for _ in 0..2 {
        let (status, stderr) = run("sh", &script, &[])?;
        assert_eq!(status, 0, "{stderr}");
        let installed = root.join("target/etc/systemd/sleep.conf.d/tillyos-magneton.conf");
        assert_eq!(read_text(&installed)?, conf);
        assert_eq!(read_text(&system.join(unit))?, service);
        let target = fs::read_link(&link).map_err(io(&link))?;
        assert_eq!(target, Path::new("/etc/systemd/system").join(unit));
    }
    let missing = share.join(unit);
    fs::remove_file(&missing).map_err(io(&missing))?;
    let (status, stderr) = run("sh", &script, &[])?;
    assert_ne!(status, 0, "hook accepted a missing unit");
    assert!(stderr.contains(unit), "{stderr}");
    Ok(())
}

#[test]
fn tmp_hook_masks_the_tmpfs_mount_and_replaces_an_existing_unit() -> Result<()> {
    let original = overlay_file("usr/lib/post-base-installer.d/11tillyos-tmp.sh")?;
    let dir = TempDir::new("tillyos-tmp-hook-")?;
    let root = dir.path();
    let unit = root.join("target/etc/systemd/system/tmp.mount");
    let script = original.replace("/target", &format!("{}/target", root.display()));
    // A fresh target, a rerun, and a target with a real unit file in place.
    for case in 0..3 {
        if case == 2 {
            fs::remove_file(&unit).map_err(io(&unit))?;
            write(&unit, "[Mount]\nWhat=tmpfs\n")?;
        }
        let (status, stderr) = run("sh", &script, &[])?;
        assert_eq!(status, 0, "{stderr}");
        let link = fs::read_link(&unit).map_err(io(&unit))?;
        assert_eq!(link, Path::new("/dev/null"), "case {case}");
    }
    Ok(())
}

#[test]
fn audio_hook_installs_the_reviewed_ucm_profile_and_conf_link() -> Result<()> {
    let profile = "MediaTek/mt8186-sof/mt6366-rt1019-rt5682s";
    let share = repo().overlay().join("usr/share/tillyos");
    let source = share.join("ucm2");
    let dir = TempDir::new("tillyos-ucm-")?;
    mkdirs(dir.path(), &["target/tmp"])?;
    // Twice: a repeated hook run must not nest or fail.
    for _ in 0..2 {
        let (code, stderr) = run_audio_hook(dir.path(), &share, 0, 0)?;
        assert_eq!(code, 0, "{stderr}");
    }
    let ucm = dir.path().join("target/usr/share/alsa/ucm2");
    for name in [
        "HiFi.conf",
        "init.conf",
        "sof-mt8186-mt6366-rt1019-rt5682s.conf",
    ] {
        assert_eq!(
            read_text(&ucm.join(profile).join(name))?,
            read_text(&source.join(profile).join(name))?
        );
    }
    assert_eq!(
        fs::read_dir(ucm.join(profile)).map_err(io(&ucm))?.count(),
        3
    );
    let link = ucm.join("conf.d/sof-mt8186_rt10/sof-mt8186_rt1019_rt5682s.conf");
    assert_eq!(
        fs::read_link(&link).map_err(io(&link))?,
        Path::new(
            "../../MediaTek/mt8186-sof/mt6366-rt1019-rt5682s/sof-mt8186-mt6366-rt1019-rt5682s.conf"
        )
    );
    assert!(read_text(&link)?.contains("init.conf"));
    let hifi = read_text(&source.join(profile).join("HiFi.conf"))?;
    // The speaker is enabled only when its UCM device is selected.
    let boot = read_text(&source.join(profile).join("init.conf"))?;
    assert!(!boot.contains("Speakers Switch") && hifi.contains("Speakers Switch' on"));
    let (_, mic) = hifi
        .split_once("SectionDevice.\"Mic\" {")
        .ok_or_else(|| Error::invalid("missing internal mic stanza"))?;
    let (enable, disable) = mic
        .split_once("DisableSequence")
        .ok_or_else(|| Error::invalid("missing internal mic disable sequence"))?;
    assert!(enable.contains("MTKAIF_DMIC Switch' on"));
    assert!(disable.contains("MTKAIF_DMIC Switch' off"));
    let desktop = share.join("desktop");
    let installed_files = [
        "etc/X11/xorg.conf.d/10-tillyos-magneton-display.conf",
        "etc/wireplumber/wireplumber.conf.d/90-tillyos-magneton-mic.conf",
        "usr/local/share/wireplumber/scripts/tillyos-magneton-mic.lua",
        "usr/local/share/applications/org.gnome.Snapshot.desktop",
    ];
    for file in installed_files {
        assert_eq!(
            read_text(&dir.path().join("target").join(file))?,
            read_text(&desktop.join(file))?,
            "{file}"
        );
    }
    Ok(())
}

/// The audio hook under sh with apt-install, log-output and `in-target dkms
/// add` mocked; the mock copies the tree to /usr/src as DKMS does.
fn run_audio_hook(root: &Path, share: &Path, apt: i32, dkms: i32) -> Result<(i32, String)> {
    let r = root.display().to_string();
    let script = overlay_file("usr/lib/post-base-installer.d/08tillyos-audio.sh")?
        .replace("/target", &format!("{r}/target"))
        .replace("/usr/share/tillyos/", &format!("{}/", share.display()))
        .replace("apt-install", "apt_install")
        .replace("log-output", "log_output")
        .replace("in-target", "in_target");
    let harness = format!(
        "apt_install() {{ echo \"apt $*\" >>\"$RECORD\"; return {apt}; }}\n\
         log_output() {{ test \"$1 $2\" = '-t tillyos' || return 88; shift 2; \"$@\"; }}\n\
         in_target() {{ test \"$1 $2\" = 'dkms add' || return 89; echo \"dkms ${{3##*/}}\" >>\"$RECORD\";\n\
           test {dkms} -eq 0 || return {dkms}; mkdir -p \"$TARGET/usr/src\"; cp -R \"$TARGET$3\" \"$TARGET/usr/src/\"; }}\n\
         {script}"
    );
    run(
        "sh",
        &harness,
        &[
            ("RECORD", format!("{r}/record")),
            ("TARGET", format!("{r}/target")),
        ],
    )
}

#[test]
fn audio_hook_registers_the_pinned_kernel_fixes_with_dkms() -> Result<()> {
    let share = repo().overlay().join("usr/share/tillyos");
    let mut trees: Vec<String> = fs::read_dir(share.join("dkms"))
        .map_err(io(&share))?
        .map(|entry| {
            Ok(entry
                .map_err(io(&share))?
                .file_name()
                .to_string_lossy()
                .into_owned())
        })
        .collect::<Result<_>>()?;
    trees.sort();
    assert_eq!(
        trees,
        [
            "tillyos-it6505-7.3.4+v9",
            "tillyos-mtk-soundcard-7.3.4+7.3.6fix",
            "tillyos-mtk-svs-7.3.4+cpu1"
        ]
    );
    for tree in &trees {
        // DKMS places a tree at /usr/src/<PACKAGE_NAME>-<PACKAGE_VERSION>.
        let conf = read_text(&share.join("dkms").join(tree).join("dkms.conf"))?;
        let field = |key: &str| {
            conf.lines()
                .find_map(|line| line.strip_prefix(key))
                .map(|value| value.trim_matches('"').to_owned())
        };
        let (name, version) = (field("PACKAGE_NAME="), field("PACKAGE_VERSION="));
        assert_eq!(
            Some(tree.clone()),
            name.zip(version).map(|(n, v)| format!("{n}-{v}"))
        );
        assert!(conf.contains("AUTOINSTALL=\"yes\""), "{tree}");
        assert!(
            conf.contains("BUILD_EXCLUSIVE_KERNEL=\"^7\\.3\\.4\\+deb13-arm64$\""),
            "{tree}"
        );
    }

    let dir = TempDir::new("tillyos-dkms-hook-")?;
    let root = dir.path();
    mkdirs(root, &["target/tmp"])?;
    // A repeated run registers nothing twice.
    for _ in 0..2 {
        let (code, stderr) = run_audio_hook(root, &share, 0, 0)?;
        assert_eq!(code, 0, "{stderr}");
    }
    let record = read_text(&root.join("record"))?;
    let expected: Vec<String> = ["apt dkms linux-headers-arm64".to_owned()]
        .into_iter()
        .chain(trees.iter().map(|tree| format!("dkms {tree}")))
        .chain(["apt dkms linux-headers-arm64".to_owned()])
        .collect();
    assert_eq!(record.lines().collect::<Vec<_>>(), expected);
    for tree in &trees {
        let source = share.join("dkms").join(tree);
        let target = root.join("target/usr/src").join(tree);
        let files = tillyos::fsutil::walk(&source)?;
        assert_eq!(files, tillyos::fsutil::walk(&target)?, "{tree}");
        for file in files.iter().filter(|file| source.join(file).is_file()) {
            assert_eq!(
                tillyos::fsutil::read(&source.join(file))?,
                tillyos::fsutil::read(&target.join(file))?,
                "{tree}/{}",
                file.display()
            );
        }
    }
    assert_eq!(
        fs::read_dir(root.join("target/tmp"))
            .map_err(io(root))?
            .count(),
        0,
        "temporary DKMS copy left in target"
    );

    // apt-install and dkms failures stop the installation.
    for (apt, dkms, expected) in [(7, 0, 7), (0, 6, 6)] {
        let dir = TempDir::new("tillyos-dkms-fail-")?;
        mkdirs(dir.path(), &["target/tmp"])?;
        let (code, stderr) = run_audio_hook(dir.path(), &share, apt, dkms)?;
        assert_eq!(code, expected, "{stderr}");
        assert!(!dir.path().join("target/usr/src").exists());
        assert_eq!(
            fs::read_dir(dir.path().join("target/tmp"))
                .map_err(io(dir.path()))?
                .count(),
            0
        );
    }

    // Media without the DKMS trees must not install silently without them.
    let dir = TempDir::new("tillyos-dkms-missing-")?;
    let empty = dir.path().join("share");
    mkdirs(dir.path(), &["target/tmp", "share/dkms"])?;
    for component in ["ucm2", "desktop"] {
        tillyos::fsutil::copy_tree(&share.join(component), &empty.join(component))?;
    }
    let (code, _) = run_audio_hook(dir.path(), &empty, 0, 0)?;
    assert_ne!(code, 0, "hook accepted media without DKMS trees");
    Ok(())
}

/// Source the frontend hook under `set -e` in a fake root; returns the exit
/// status and the resulting "frontend|display" (or stderr on failure).
fn run_frontend_hook(
    root: &Path,
    frontend: &str,
    xorg_running: bool,
    extra: &str,
) -> Result<(i32, String)> {
    let r = root.display().to_string();
    let hook = overlay_file("usr/lib/debian-installer.d/S63tillyos-frontend")?
        .replace("/tmp/.X11-unix/", &format!("{r}/tmp/.X11-unix/"))
        .replace("/usr/lib/cdebconf/", &format!("{r}/usr/lib/cdebconf/"))
        .replace("/dev/kmsg", &format!("{r}/dev/kmsg"));
    write(&root.join("hook"), hook)?;
    let script = format!(
        "set -e\npidof() {{ [ \"$1\" = Xorg ] && [ \"$XORG\" = 1 ]; }}\n{extra}\n\
         DEBIAN_FRONTEND={frontend}; export DEBIAN_FRONTEND; DISPLAY=:0; export DISPLAY\n\
         . \"$ROOT/hook\"\necho \"$DEBIAN_FRONTEND|${{DISPLAY-unset}}\" >&2"
    );
    run(
        "sh",
        &script,
        &[
            ("ROOT", r),
            ("XORG", if xorg_running { "1" } else { "0" }.into()),
        ],
    )
}

#[test]
fn frontend_hook_falls_back_to_text_only_when_x_is_not_running() -> Result<()> {
    let dir = TempDir::new("tillyos-frontend-hook-")?;
    let root = dir.path();
    mkdirs(root, &["tmp/.X11-unix", "usr/lib/cdebconf/frontend", "dev"])?;
    for name in ["gtk.so", "newt.so", "text.so"] {
        write(&root.join("usr/lib/cdebconf/frontend").join(name), b"")?;
    }
    let kmsg = root.join("dev/kmsg");
    write(&kmsg, b"")?;
    let socket = root.join("tmp/.X11-unix/X0");
    let listener = std::os::unix::net::UnixListener::bind(&socket).map_err(io(&socket))?;

    // X running with its socket: the graphical installer is kept.
    assert_eq!(
        run_frontend_hook(root, "gtk", true, "")?,
        (0, "gtk|:0\n".into())
    );
    assert_eq!(read_text(&kmsg)?, "tillyos: installer frontend gtk\n");
    // X exited: newt, and no stale DISPLAY for the text frontend.
    assert_eq!(
        run_frontend_hook(root, "gtk", false, "")?,
        (0, "newt|unset\n".into())
    );
    // An already chosen text frontend and the live installer are left alone.
    assert_eq!(
        run_frontend_hook(root, "newt", false, "")?,
        (0, "newt|:0\n".into())
    );
    let live = "LIVE_INSTALLER_MODE=1";
    assert_eq!(
        run_frontend_hook(root, "gtk", false, live)?,
        (0, "gtk|:0\n".into())
    );

    // X process present but no display socket.
    drop(listener);
    fs::remove_file(&socket).map_err(io(&socket))?;
    assert_eq!(
        run_frontend_hook(root, "gtk", true, "")?,
        (0, "newt|unset\n".into())
    );
    // Without newt the plain text frontend is used.
    let newt = root.join("usr/lib/cdebconf/frontend/newt.so");
    fs::remove_file(&newt).map_err(io(&newt))?;
    assert_eq!(
        run_frontend_hook(root, "gtk", false, "")?,
        (0, "text|unset\n".into())
    );
    // Logging is best effort under set -e.
    fs::remove_file(&kmsg).map_err(io(&kmsg))?;
    fs::remove_dir(root.join("dev")).map_err(io(root))?;
    assert_eq!(
        run_frontend_hook(root, "gtk", true, "")?,
        (0, "text|unset\n".into())
    );
    Ok(())
}
