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

// Debian Installer's busybox-udeb omits whole-line, NUL and context options
// from grep. Keep that constraint in host hook tests.
fn run_with_installer_grep(script: &str, env: &[(&str, String)]) -> Result<(i32, String)> {
    let restricted_grep = r#"
grep() {
    for arg do
        case "$arg" in
            --) break ;;
            -*[x-zABC]*) echo "unsupported installer grep option: $arg" >&2; return 2 ;;
            -*) ;;
            *) break ;;
        esac
    done
    command grep "$@"
}
"#;
    run("sh", &format!("{restricted_grep}\n{script}"), env)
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
fn network_choice_skips_dhcp_and_ntp_only_on_explicit_skip() -> Result<()> {
    let templates = overlay_file("usr/share/tillyos/installer/network.templates")?;
    assert!(templates.contains("Template: tillyos/skip\nType: text\nDescription: Skip\n"));
    let script = overlay_file("usr/lib/tillyos/network-choice.sh")?.replace(
        ". /usr/share/debconf/confmodule",
        r#"
db_fget() { RET=$PRESEEDED; }
db_get() {
    case "$1" in
        netcfg/hostname) RET=; if [ "$PRESEEDED" = true ]; then RET=custom; fi ;;
        netcfg/get_hostname) RET=tillyos-42 ;;
        netcfg/enable) RET=true ;;
        tillyos/network-choice) RET=$CHOICE ;;
    esac
}
db_capb() { :; }
db_settitle() { :; }
db_register() { echo "register $*" >&2; }
db_input() { echo "input $*" >&2; }
db_go() { return "$GO"; }
db_set() { echo "set $*" >&2; }
db_fset() { echo "fset $*" >&2; }
"#,
    );
    let dir = TempDir::new("tillyos-network-")?;
    mock_bin(dir.path(), "debconf-loadtemplate", "exit 0")?;
    for (frontend, go, choice, preseeded, skip) in [
        ("gtk", 0, "", false, false),
        ("gtk", 30, "", false, true),
        ("newt", 30, "", false, true),
        ("text", 0, "Skip", false, true),
        ("text", 0, "Continue", false, false),
        ("gtk", 30, "", true, false),
    ] {
        let mut env = path_env(dir.path());
        env.extend([
            ("DEBIAN_FRONTEND", frontend.into()),
            ("GO", go.to_string()),
            ("CHOICE", choice.into()),
            ("PRESEEDED", preseeded.to_string()),
        ]);
        let (code, log) = run("sh", &script, &env)?;
        assert_eq!(code, 0, "{log}");
        assert_eq!(log.contains("set netcfg/hostname tillyos-42"), !preseeded);
        if preseeded {
            assert!(log.is_empty(), "{log}");
        } else if frontend == "text" {
            assert!(log.contains("input critical tillyos/network-choice"));
        } else {
            assert!(log.contains("register tillyos/skip debconf/button-goback\n"));
            assert!(log.ends_with("register debconf/button-goback debconf/button-goback\n"));
        }
        assert_eq!(log.contains("set netcfg/enable false"), skip);
        assert_eq!(log.contains("set clock-setup/ntp false"), skip);
        assert_eq!(log.contains("fset clock-setup/ntp seen true"), skip);
    }
    Ok(())
}

#[test]
fn hostname_default_preserves_explicit_answers_and_uses_fresh_randomness() -> Result<()> {
    let preseed = overlay_file("preseed.cfg")?;
    assert!(preseed.contains("d-i netcfg/get_hostname string tillyos\n"));
    assert!(preseed.contains("d-i netcfg/get_hostname seen false\n"));
    assert!(preseed.contains("hostname-default.sh; /usr/lib/tillyos/dvd-medium.sh"));
    let script = overlay_file("usr/lib/tillyos/hostname-default.sh")?
        .replace(". /usr/share/debconf/confmodule", "")
        .replace("/proc/sys/kernel/random/uuid", "\"$TEST_UUID\"");
    let dir = TempDir::new("tillyos-hostname-")?;
    let uuid = dir.path().join("uuid");
    let mock = r#"
db_fget() { RET=$TEST_SEEN; }
db_get() { RET=$TEST_VALUE; }
db_set() { printf '%s=%s' "$1" "$2" >&2; }
"#;
    let check = |seen: &str, value: &str| {
        run(
            "sh",
            &format!("{mock}\n{script}"),
            &[
                ("TEST_SEEN", seen.to_owned()),
                ("TEST_VALUE", value.to_owned()),
                ("TEST_UUID", uuid.to_string_lossy().into_owned()),
            ],
        )
    };
    write(&uuid, b"0000002a-807b-46c8-96f5-55d2ef77cb09\n")?;
    assert_eq!(
        check("false", "tillyos")?,
        (0, "netcfg/get_hostname=tillyos-42".into())
    );
    write(&uuid, b"ffffffff-807b-46c8-96f5-55d2ef77cb09\n")?;
    assert_eq!(
        check("false", "tillyos")?,
        (0, "netcfg/get_hostname=tillyos-4294967295".into())
    );
    assert_eq!(check("true", "tillyos")?, (0, String::new()));
    assert_eq!(check("false", "office")?, (0, String::new()));
    assert_eq!(check("false", "tillyos-42")?, (0, String::new()));
    write(&uuid, b"invalid\n")?;
    assert_eq!(check("false", "tillyos")?, (0, String::new()));
    Ok(())
}

#[test]
fn installer_ssh_is_off_in_the_default_preseed() -> Result<()> {
    assert!(!overlay_file("preseed.cfg")?.contains("network-console"));
    // Its udeb and dependencies come from the medium.
    let lock = repo().dvd_packages_lock()?;
    for udeb in [
        "network-console",
        "openssh-server-udeb",
        "openssh-client-udeb",
    ] {
        assert!(
            lock.udebs.iter().any(|pin| pin.package == udeb),
            "{udeb} is not on the DVD"
        );
    }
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

/// The hook installs exactly the listed packages, by name, from the medium.
/// (They once rode in the initrd as well, about 50 MB of RAM and signed
/// kernel slot for files the DVD already carries.)
#[test]
fn packages_hook_installs_every_listed_tillyos_package() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/07tillyos-packages.sh")?;
    let names: Vec<String> = ["tillyos-basesystem", "tillyos-branding", "tillyos-settings"]
        .map(str::to_owned)
        .to_vec();
    for (case, list, expected) in [
        ("ok", tillyos::packages::names_file(&names), 0),
        // A list without its final newline still names every package.
        (
            "no-final-newline",
            tillyos::packages::names_file(&names).trim_end().to_owned(),
            0,
        ),
        ("apt-fails", tillyos::packages::names_file(&names), 9),
        ("empty-list", "\n".to_owned(), 1),
    ] {
        let dir = TempDir::new("tillyos-packages-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/etc/apt/preferences.d", "list"])?;
        let bootstrap_mesa = root.join("target/etc/apt/preferences.d/tillyos-installer-mesa.pref");
        write(&bootstrap_mesa, "temporary Mesa preference")?;
        write(&root.join("list/packages"), &list)?;
        mock_bin(root, "apt-install", "exit \"$TEST_APT_STATUS\"")?;
        let r = root.display().to_string();
        let script = original.replace("/target", &format!("{r}/target")).replace(
            "/usr/share/tillyos/installer/packages",
            &format!("{r}/list/packages"),
        );
        let mut env = path_env(root);
        env.push((
            "TEST_APT_STATUS",
            if case == "apt-fails" { "9" } else { "0" }.into(),
        ));
        let (code, stderr) = run("sh", &script, &env)?;
        assert_eq!(code, expected, "{case}: {stderr}");
        assert_eq!(bootstrap_mesa.exists(), expected != 0, "{case}");
        let installs: Vec<String> = calls(root)
            .into_iter()
            .filter(|call| call.starts_with("apt-install"))
            .collect();
        if case == "empty-list" {
            assert!(installs.is_empty(), "{installs:?}");
        } else {
            assert_eq!(installs, [format!("apt-install {}", names.join(" "))]);
        }
    }
    Ok(())
}

/// ShellMate is selected on the Software selection screen and installed from
/// the medium; the hook updates it from the TillyOS archive. An unreachable
/// archive is logged, never fatal, and an unselected ShellMate stays out.
#[test]
fn shellmate_hook_updates_a_selected_shellmate_and_never_fails_the_installation() -> Result<()> {
    let hook = overlay_file("usr/lib/finish-install.d/08tillyos-shellmate.sh")?;
    for (case, selected, update, install, calls) in [
        ("skip", true, 0, 0, ""),
        (
            "ok",
            true,
            0,
            0,
            "log-output -t tillyos in-target apt-get -o Dir::Etc::sourcelist=sources.list.d/tillyos.sources -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false -o APT::Update::Error-Mode=any update\napt-install shellmate\n",
        ),
        (
            "offline",
            true,
            100,
            0,
            "log-output -t tillyos in-target apt-get -o Dir::Etc::sourcelist=sources.list.d/tillyos.sources -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false -o APT::Update::Error-Mode=any update\nlogger -t tillyos TillyOS archive refresh failed; keeping shellmate from the medium\napt-install shellmate\n",
        ),
        (
            "update-fails",
            true,
            0,
            100,
            "log-output -t tillyos in-target apt-get -o Dir::Etc::sourcelist=sources.list.d/tillyos.sources -o Dir::Etc::sourceparts=- -o APT::Get::List-Cleanup=false -o APT::Update::Error-Mode=any update\napt-install shellmate\nlogger -t tillyos shellmate was not updated; later: sudo apt upgrade\n",
        ),
        (
            "not-selected",
            false,
            0,
            0,
            "logger -t tillyos shellmate was not selected; later: sudo apt install shellmate\n",
        ),
    ] {
        let dir = TempDir::new("tillyos-shellmate-hook-")?;
        let root = dir.path();
        mkdirs(root, &["bin", "target/var/lib/dpkg/info"])?;
        if selected {
            write(&root.join("target/var/lib/dpkg/info/shellmate.list"), "")?;
        }
        let script = hook
            .replace("/target", &format!("{}/target", root.display()))
            .replace(
                ". /usr/share/debconf/confmodule",
                if case == "skip" {
                    r#"db_get() { RET=false; [ "$1" = netcfg/enable ]; }"#
                } else {
                    "db_get() { RET=true; }"
                },
            );
        write(&root.join("calls"), "")?;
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
            write(
                &target.join("partition"),
                name.trim_start_matches(char::is_alphabetic),
            )?;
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
    for prefix in [
        "/proc/",
        "/sys/",
        "/dev/",
        "/run/",
        "/var/log/",
        "/var/lib/",
    ] {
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
    if [[ $2 == TYPE=iso9660 ]]; then printf '%s\n' "${ISO9660-}"; return 0; fi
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
        "log-writer-elsewhere",
        "log-writer-prefix",
        "log-writer-on-dvd",
        "log-writer-without-partition",
    ] {
        let dir = TempDir::new("tillyos-guard-")?;
        let root = dir.path();
        let cmdline = if case == "missing" {
            "quiet".to_owned()
        } else {
            format!("{GUID} quiet")
        };
        fake_system(root, &["sda1", "sda2", "sda3"], &cmdline)?;
        let r = root.display().to_string();
        if case.starts_with("log-writer") || case == "with-log-writer" {
            write(&root.join("run/tillyos-log.pid"), "4242\n")?;
        }
        match case {
            "with-log-writer" => write(
                &root.join("run/tillyos-log.part"),
                format!("{r}/dev/sda3\n"),
            )?,
            "log-writer-prefix" => write(
                &root.join("run/tillyos-log.part"),
                format!("{r}/dev/sdaa1\n"),
            )?,
            "log-writer-on-dvd" => write(
                &root.join("run/tillyos-log.part"),
                format!("{r}/dev/sda2\n"),
            )?,
            // A log partition on another disk is never left writable.
            "log-writer-elsewhere" => write(
                &root.join("run/tillyos-log.part"),
                format!("{r}/dev/sdb1\n"),
            )?,
            _ => {}
        }
        write(&root.join("guard.sh"), localise(&original, root)?)?;
        let mut matches = format!("{r}/dev/sda1");
        if case == "ambiguous" {
            matches += &format!("\n{r}/dev/sdb");
        }
        let mut env = mock_env(root, case, matches);
        env.push(("GUARD", format!("{r}/guard.sh")));
        let (code, stderr) = run("bash", &format!("{MOCKS}source \"$GUARD\"\n"), &env)?;
        let ok = !matches!(case, "missing" | "ambiguous" | "probe-failed");
        assert_eq!(code, if ok { 0 } else { 1 }, "{case}: {stderr}");
        let protected = read_text(&root.join("writes")).unwrap_or_default();
        // The diagnostic log partition and its disk stay writable while the
        // writer runs; everything else on the medium is read-only.
        let names: &[&str] = match case {
            "with-log-writer" => &["sda1", "sda2"],
            _ if ok => &["sda", "sda1", "sda2", "sda3"],
            _ => &[],
        };
        let expected: Vec<String> = names.iter().map(|n| format!("{r}/dev/{n}")).collect();
        assert_eq!(protected.lines().collect::<Vec<_>>(), expected, "{case}");
        if ok {
            assert_eq!(
                read_text(&root.join("run/tillyos-install-medium"))?.trim(),
                format!("{r}/dev/sda")
            );
        }
        // The writer keeps running until finish-install stops it.
        assert!(
            read_text(&root.join("writes.kill")).is_err(),
            "{case}: log writer stopped at partitioning"
        );
    }
    Ok(())
}

#[test]
fn diagnostic_log_writer_overwrites_generated_files_in_place() -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    // The smoke test and a pulled USB stick cut power at any moment, so a pass
    // must not allocate and free FAT clusters for files rewritten every 3
    // seconds (#34): they keep their directory entry and shrink in place.
    let dir = TempDir::new("tillyos-logsnapshot-")?;
    let root = dir.path();
    let boot = root.join("volume/boot-1");
    mkdirs(root, &["volume/boot-1", "proc", "sys/module/mtk_sd"])?;
    let snapshot = || -> Result<()> {
        let status = Command::new(env!("CARGO_BIN_EXE_tillyos-diagnostic-log"))
            .arg(&boot)
            .arg(root)
            .status()
            .map_err(io(&boot))?;
        assert!(status.success(), "{status}");
        Ok(())
    };
    write(&root.join("proc/uptime"), "12345.67 30000.00\n")?;
    snapshot()?;
    let uptime = boot.join("uptime.txt");
    let inode = fs::metadata(&uptime).map_err(io(&uptime))?.ino();
    write(&root.join("proc/uptime"), "9.5 3.0\n")?;
    snapshot()?;
    assert_eq!(read_text(&uptime)?, "9.5 3.0\n");
    assert_eq!(fs::metadata(&uptime).map_err(io(&uptime))?.ino(), inode);
    assert_eq!(read_text(&boot.join("modules.txt"))?, "mtk_sd\n");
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
    write(&root.join("var/log/syslog.0"), "rotated syslog\n")?;
    write(&root.join("var/log/Xorg.0.log"), "fake Xorg log\n")?;
    mkdirs(root, &["proc/bus/input"])?;
    write(
        &root.join("proc/bus/input/devices"),
        "N: Name=\"cros_ec\"\n",
    )?;
    mkdirs(root, &["var/lib/dpkg", "var/lib/cdebconf"])?;
    write(
        &root.join("var/lib/dpkg/status"),
        "Package: apt-setup-udeb\n",
    )?;
    write(
        &root.join("var/lib/cdebconf/questions.dat"),
        "Name: apt-setup/use_mirror\nValue: false\n\n\
         Name: passwd/user-password\nValue: secret\n\n\
         Name: netcfg/wireless_wpa\nValue: wifisecret\n\n\
         Name: pkgsel/run_tasksel\nValue: true\n\
         Name: passwd/root-password\nValue: another-secret\n",
    )?;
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
    let script = localise(&overlay_file("usr/lib/tillyos/diagnostic-volume.sh")?, root)?.replace(
        "/usr/lib/tillyos/tillyos-diagnostic-log",
        "diagnostic_snapshot",
    );
    write(&root.join("writer.sh"), script)?;
    mock_bin(root, "dmesg", "echo 'fake kernel log'")?;
    mock_bin(root, "ps", "echo 'PID USER STAT COMMAND'")?;
    mock_bin(root, "sync", ":")?;
    let r = root.display().to_string();
    let mut env = mock_env(root, "valid", format!("{r}/dev/sda1"));
    env.push(("TEST_ROOT", r.clone()));
    env.push((
        "DIAGNOSTIC_BIN",
        env!("CARGO_BIN_EXE_tillyos-diagnostic-log").to_owned(),
    ));
    env.push(("WRITER", format!("{r}/writer.sh")));
    env.push(("DONE", format!("{r}/run/tillyos-log/boot-1/uptime.txt")));
    // Start the writer, wait for its first snapshot, then stop it as the guard does.
    let harness = format!(
        "{MOCKS}unset -f kill\nexport PATH=\"$TEST_ROOT/bin:$PATH\"\n\
         diagnostic_snapshot() {{ \"$DIAGNOSTIC_BIN\" \"$1\" \"$TEST_ROOT\"; }}\n\
         (source \"$WRITER\") & writer=$!\n\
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
    assert_eq!(read_text(&boot.join("syslog.0.txt"))?, "rotated syslog\n");
    assert_eq!(read_text(&boot.join("xorg.txt"))?, "fake Xorg log\n");
    assert_eq!(read_text(&boot.join("input.txt"))?, "N: Name=\"cros_ec\"\n");
    assert_eq!(
        read_text(&boot.join("udebs.txt"))?,
        "Package: apt-setup-udeb\n"
    );
    // Package-source answers only: never passwords or the Wi-Fi passphrase.
    let answers = read_text(&boot.join("answers.txt"))?;
    assert!(
        answers.contains("apt-setup/use_mirror") && answers.contains("pkgsel/run_tasksel"),
        "{answers}"
    );
    assert!(
        !answers.contains("secret") && !answers.contains("passwd"),
        "{answers}"
    );
    // Copies are renamed into place; no temporary file is left.
    for entry in fs::read_dir(&boot).map_err(io(&boot))? {
        let name = entry.map_err(io(&boot))?.file_name();
        let name = name.to_string_lossy();
        assert!(
            !name.ends_with(".new") && !name.ends_with(".tmp"),
            "left {name}"
        );
    }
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
        !root.join("run/tillyos-log.pid").exists() && !root.join("run/tillyos-log.part").exists(),
        "pid or partition file left behind"
    );
    Ok(())
}

#[test]
fn finish_install_stops_the_log_writer_and_never_fails() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/99tillyos-log.sh")?;
    for case in ["running", "none", "already-exited", "0", "-1", "1", "bad"] {
        let dir = TempDir::new("tillyos-logstop-")?;
        let root = dir.path();
        mkdirs(root, &["run"])?;
        let pidfile = root.join("run/tillyos-log.pid");
        if case != "none" {
            write(
                &pidfile,
                if matches!(case, "running" | "already-exited") {
                    "4242\n"
                } else {
                    case
                },
            )?;
        }
        let r = root.display().to_string();
        let script = original.replace("/run/", &format!("{r}/run/"));
        // The writer removes its pid file when it stops; an exited one cannot.
        let kill = if case == "already-exited" {
            "kill() { printf '%s\\n' \"$*\" >>\"$TEST_ROOT/kill\"; return 1; }\n".to_owned()
        } else {
            "kill() { printf '%s\\n' \"$*\" >>\"$TEST_ROOT/kill\"; rm -f \"$TEST_ROOT/run/tillyos-log.pid\"; }\n"
                .to_owned()
        };
        let sleep = "sleep() { exit 42; }\n";
        let (code, stderr) = run(
            "bash",
            &format!("{kill}{sleep}{script}"),
            &[("TEST_ROOT", r)],
        )?;
        assert_eq!(code, 0, "{case}: {stderr}");
        let killed = read_text(&root.join("kill")).ok();
        if !matches!(case, "running" | "already-exited") {
            assert!(killed.is_none(), "kill without a writer");
        } else {
            assert_eq!(killed.as_deref(), Some("-TERM 4242\n"), "{case}");
        }
        if case == "running" {
            assert!(!pidfile.exists(), "{case}: did not wait for the writer");
        }
    }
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
    let script = localise(&overlay_file("usr/lib/tillyos/diagnostic-volume.sh")?, root)?;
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
    for (cmdline, expected) in [
        ("quiet", false),
        ("other=tillyos.log tillyosXlog tillyos.log-extra", false),
        ("tillyos.log=1", true),
        ("console=tty0 tillyos.log ---", true),
    ] {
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
                "/usr/lib/tillyos/diagnostic-volume.sh",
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
fn keyboard_startup_retries_only_the_unbound_magneton_ec() -> Result<()> {
    let hook = overlay_file("usr/lib/debian-installer-startup.d/S34tillyos-keyboard")?;
    for (board, bound, recovers, retries) in [
        ("linux,dummy-virt", false, false, 0),
        ("google,steelix", true, false, 0),
        ("google,steelix", false, true, 1),
        ("google,steelix", false, false, 3),
    ] {
        let dir = TempDir::new("tillyos-ec-")?;
        let root = dir.path();
        let ec = "sys/devices/platform/soc/11010000.spi/spi_master/spi1/spi1.0";
        let bus = root.join("sys/bus/spi");
        let driver = bus.join("drivers/cros-ec-spi");
        mkdirs(
            root,
            &[
                "dev",
                "proc/device-tree",
                "proc/bus/input",
                "sys/bus/spi/devices/spi0.0",
                "sys/bus/spi/drivers/cros-ec-spi",
                ec,
            ],
        )?;
        symlink(root.join(ec), bus.join("devices/spi1.0")).map_err(io(&bus))?;
        let ec_driver = root.join(ec).join("driver");
        let bind = driver.join("bind");
        let input = root.join("proc/bus/input/devices");
        let keyboard = "N: Name=\"cros_ec\"";
        if bound {
            symlink(&driver, &ec_driver).map_err(io(&ec_driver))?;
        }
        write(
            &input,
            if bound {
                format!("{keyboard}\n")
            } else {
                String::new()
            },
        )?;
        write(&bind, b"")?;
        write(
            &root.join("proc/device-tree/compatible"),
            format!("{board}\0test,other\0"),
        )?;
        let script = localise(&hook, root)?;
        let log = root.join("log");
        write(&log, b"")?;
        let mocks = r#"set -eu
logger() { printf '%s\n' "$*" >>"$LOG"; }
udevadm() { :; }
sleep() {
    if [ "$RECOVERS" = true ] && [ "$(cat "$BIND")" = spi1.0 ]; then
        ln -s "$DRIVER" "$EC_DRIVER"
        printf '%s\n' 'N: Name="cros_ec"' >"$INPUT"
    fi
}
"#;
        let env = [
            ("LOG", log.display().to_string()),
            ("RECOVERS", recovers.to_string()),
            ("BIND", bind.display().to_string()),
            ("DRIVER", driver.display().to_string()),
            ("EC_DRIVER", ec_driver.display().to_string()),
            ("INPUT", input.display().to_string()),
        ];
        let (code, stderr) = run_with_installer_grep(&format!("{mocks}\n{script}"), &env)?;
        assert_eq!(code, 0, "{stderr}");
        assert_eq!(
            read_text(&bind)?.trim(),
            if retries == 0 { "" } else { "spi1.0" },
            "{stderr}"
        );
        let log = read_text(&log)?;
        assert_eq!(log.matches("Retrying Magneton EC probe").count(), retries);
        assert_eq!(
            log.contains("built-in keyboard registered"),
            bound || recovers
        );
        if board == "linux,dummy-virt" {
            assert!(log.is_empty());
        } else if !bound && !recovers {
            assert!(log.contains("built-in keyboard did not register"));
        }
    }
    Ok(())
}

#[test]
fn cpufreq_startup_loads_mt8186_scaling_and_never_fails() -> Result<()> {
    let hook = overlay_file("usr/lib/debian-installer-startup.d/S35tillyos-cpufreq")?;
    for (board, loads) in [
        ("linux,dummy-virt", true),
        ("mediatek,mt8186", true),
        ("mediatek,mt8186", false),
    ] {
        let dir = TempDir::new("tillyos-cpufreq-")?;
        let root = dir.path();
        mkdirs(
            root,
            &["dev", "proc/device-tree", "sys/devices/system/cpu/cpufreq"],
        )?;
        write(
            &root.join("proc/device-tree/compatible"),
            format!("google,steelix\0{board}\0"),
        )?;
        let script = localise(&hook, root)?;
        let log = root.join("log");
        write(&log, b"")?;
        let mocks = r#"set -eu
logger() { printf '%s\n' "$*" >>"$LOG"; }
modprobe() {
    printf '%s\n' "$1" >>"$LOG.modules"
    [ "$LOADS" = true ] || return 1
    for policy in "$CPUFREQ/policy0" "$CPUFREQ/policy6"; do
        mkdir -p "$policy"
        echo mtk-cpufreq >"$policy/scaling_driver"
        echo schedutil >"$policy/scaling_governor"
    done
}
"#;
        let env = [
            ("LOG", log.display().to_string()),
            ("LOADS", loads.to_string()),
            (
                "CPUFREQ",
                root.join("sys/devices/system/cpu/cpufreq")
                    .display()
                    .to_string(),
            ),
        ];
        // Sourced, as debian-installer-startup does for non-executable hooks.
        let (code, stderr) = run_with_installer_grep(&format!("{mocks}\n{script}\n"), &env)?;
        assert_eq!(code, 0, "{stderr}");
        let log = read_text(&log)?;
        let modules = fs::read_to_string(root.join("log.modules")).unwrap_or_default();
        if board == "linux,dummy-virt" {
            assert!(modules.is_empty() && log.is_empty(), "{log}");
        } else {
            assert_eq!(modules, "mtk-cci-devfreq\nmediatek-cpufreq\nlvts_thermal\n");
            if loads {
                let governor = root.join("sys/devices/system/cpu/cpufreq/policy6/scaling_governor");
                assert_eq!(read_text(&governor)?, "schedutil\n");
                for i in 0..5 {
                    let zone = root.join(format!("sys/class/thermal/thermal_zone{i}"));
                    mkdirs(&zone, &["cdev0"])?;
                    let name = if i < 3 {
                        format!("little{i}")
                    } else {
                        format!("big{}", i - 3)
                    };
                    write(&zone.join("type"), format!("cpu-{name}-thermal\n"))?;
                    write(&zone.join("sustainable_power"), "1500\n")?;
                    write(&zone.join("cdev0/cur_state"), "0\n")?;
                    write(&zone.join("policy"), "step_wise\n")?;
                    write(&zone.join("temp"), "55000\n")?;
                }
                let zone = root.join("sys/class/thermal/thermal_zone4");
                let policy = zone.join("policy");
                fs::remove_file(&policy).map_err(io(&policy))?;
                for (name, state, temp, has_policy, expected) in [
                    ("big1", "0", "55000", false, "schedutil"),
                    ("big0", "0", "55000", true, "schedutil"),
                    ("big1", "-1", "55000", true, "schedutil"),
                    ("big1", "0", "82000", true, "schedutil"),
                    ("big1", "0", "55000", true, "performance"),
                ] {
                    if has_policy {
                        write(&policy, "step_wise\n")?;
                    }
                    write(&zone.join("type"), format!("cpu-{name}-thermal\n"))?;
                    write(&zone.join("cdev0/cur_state"), format!("{state}\n"))?;
                    write(&zone.join("temp"), format!("{temp}\n"))?;
                    let (code, stderr) =
                        run_with_installer_grep(&format!("{mocks}\n{script}\n"), &env)?;
                    assert_eq!(code, 0, "{stderr}");
                    for cpu in [0, 6] {
                        let path = root.join(format!(
                            "sys/devices/system/cpu/cpufreq/policy{cpu}/scaling_governor"
                        ));
                        assert_eq!(read_text(&path)?.trim(), expected, "{name} {state} {temp}");
                    }
                }
                assert_eq!(read_text(&policy)?, "power_allocator\n");
            }
            assert_eq!(
                log.contains("CPU frequency scaling: mtk-cpufreq"),
                loads,
                "{log}"
            );
            assert_eq!(
                log.matches("Cannot load").count(),
                if loads { 0 } else { 2 }
            );
        }
    }
    Ok(())
}

#[test]
fn partman_discards_only_the_readonly_medium() -> Result<()> {
    let original = overlay_file("usr/lib/partman/init.d/31tillyos-media-hide.sh")?;
    for case in [
        "valid",
        "wrong-device",
        "not-readonly",
        "log-partition-writable",
        "wrong-log-partition",
        "missing-writer",
    ] {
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
        let readonly = if case == "valid" || case == "wrong-device" {
            1
        } else {
            0
        };
        if matches!(
            case,
            "log-partition-writable" | "wrong-log-partition" | "missing-writer"
        ) {
            mkdirs(
                root,
                &["sys/class/block/sda/sda3", "sys/class/block/sda/sda2"],
            )?;
            write(&root.join("sys/class/block/sda/sda3/partition"), "3\n")?;
            write(&root.join("sys/class/block/sda/sda2/partition"), "2\n")?;
            write(
                &root.join("logpart"),
                if case == "wrong-log-partition" {
                    "/dev/sda2\n"
                } else {
                    "/dev/sda3\n"
                },
            )?;
            if case != "missing-writer" {
                write(&root.join("pid"), "4242\n")?;
            }
        }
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
                ". /usr/lib/tillyos/medium.sh",
                &overlay_file("usr/lib/tillyos/medium.sh")?,
            )
            .replace(
                "/sys/class/block/",
                &format!("{}/sys/class/block/", root.display()),
            )
            .replace(
                "/run/tillyos-log.pid",
                &root.join("pid").display().to_string(),
            )
            .replace(
                "/lib/partman/lib/base.sh",
                &root.join("base.sh").display().to_string(),
            )
            .replace(
                "/run/tillyos-install-medium",
                &root.join("record").display().to_string(),
            )
            .replace(
                "/run/tillyos-log.part",
                &root.join("logpart").display().to_string(),
            );
        let (code, stderr) = run("sh", &script, &[])?;
        let hidden = matches!(case, "valid" | "log-partition-writable");
        assert_eq!(code, if hidden { 0 } else { 1 }, "{case}: {stderr}");
        assert!(target.exists(), "{case}: other disk discarded");
        assert_eq!(medium.exists(), !hidden, "{case}");
        let closed = read_text(&root.join("closed")).ok();
        if hidden {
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
    for case in ["ok", "apt-fails", "missing", "ambiguous", "symlink"] {
        let dir = TempDir::new("tillyos-target-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/tmp", "firmware", "bin"])?;
        let package = root.join("firmware/firmware-mediatek_fixture_all.deb");
        if case != "missing" {
            write(&package, "pinned package fixture")?;
        }
        if case == "ambiguous" {
            write(
                &root.join("firmware/firmware-mediatek_other_all.deb"),
                "other",
            )?;
        } else if case == "symlink" {
            let source = root.join("other.deb");
            fs::rename(&package, &source).map_err(io(&source))?;
            symlink(&source, &package).map_err(io(&package))?;
        }
        mock_bin(root, "logger", "exit 0")?;
        let apt = root.join("bin/apt-install");
        write(
            &apt,
            "#!/bin/sh\ntouch \"$TEST_ROOT/attempted\"\ncase \"$1\" in /tmp/*/firmware-mediatek.deb) ;; *) exit 100 ;; esac\n\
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
                (
                    "TEST_APT_STATUS",
                    if case == "apt-fails" { "9" } else { "0" }.into(),
                ),
            ],
        )?;
        let expected = match case {
            "ok" => 0,
            "apt-fails" => 9,
            _ => 1,
        };
        assert_eq!(code, expected, "{case}: {stderr}");
        assert_eq!(
            root.join("attempted").exists(),
            matches!(case, "ok" | "apt-fails"),
            "{case}"
        );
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
    // The DVD path stages preferences without contacting the mirror.
    // The kernel comes from the medium and finish-install adds backports.
    for (mirror, apt_status, expected) in [
        ("https://deb.debian.org/debian", 0, 0),
        ("http://mirror.example/debian", 9, 9),
        ("file:///cdrom/", 0, 0),
        ("cdrom:[TillyOS]/", 0, 0),
        ("", 0, 0),
        // The URI follows any options.
        ("[signed-by=/k.gpg] https://mirror.example/debian", 0, 0),
        ("[arch=arm64 trusted=yes] cdrom:[TillyOS]/", 0, 0),
        // base-installer wrote no list: the kernel comes from the medium.
        ("no list", 0, 0),
    ] {
        let dir = TempDir::new("tillyos-kernel-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/etc/apt"])?;
        if mirror != "no list" {
            write(
                &root.join("target/etc/apt/sources.list"),
                format!(
                    "# ignored\ndeb-src https://source.example/debian trixie main\ndeb {mirror} trixie main\n"
                ),
            )?;
        }
        let uri = mirror.rsplit("] ").next().unwrap_or(mirror);
        let r = root.display().to_string();
        let script = original.replace("/target", &format!("{r}/target")).replace(
            "/usr/share/tillyos/",
            &repo()
                .overlay()
                .join("usr/share/tillyos/")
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
        let network = uri.starts_with("http");
        assert_eq!(root.join("updated").exists(), network);
        assert_eq!(
            read_text(&root.join("target/etc/apt/preferences.d/tillyos-kernel-backports"))?,
            overlay_file("usr/share/tillyos/kernel-backports.pref")?
        );
        assert_eq!(
            read_text(&root.join("target/etc/apt/preferences.d/tillyos-installer-mesa.pref"))?,
            overlay_file("usr/share/tillyos/mesa-backports.pref")?
        );
        let sources = root.join("target/etc/apt/sources.list.d/tillyos-kernel-backports.sources");
        assert_eq!(sources.exists(), network, "{mirror}");
        if network {
            let source = read_text(&sources)?;
            assert!(source.contains(&format!("URIs: {uri}\n")), "{source}");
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
        // Options before the URI, also on a security line.
        (
            "deb [arch=arm64 signed-by=/k.gpg] http://security.example/debian-security trixie-security main\n\
             deb [signed-by=/k.gpg] https://mirror.example/debian/ trixie main\n",
            "https://mirror.example/debian/",
        ),
        // No list at all.
        ("", "https://deb.debian.org/debian/"),
    ] {
        let dir = TempDir::new("tillyos-backports-hook-")?;
        let root = dir.path();
        mkdirs(root, &["target/etc/apt"])?;
        if !sources_list.is_empty() {
            write(&root.join("target/etc/apt/sources.list"), sources_list)?;
        }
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
fn basesystem_installs_the_offline_stateless_video_decoder() -> Result<()> {
    let control = read_text(&repo().root.join("debian/control"))?.replace("\n ", " ");
    let decoder = "gstreamer1.0-plugins-bad";
    let depends = control
        .split("\n\n")
        .find(|p| p.starts_with("Package: tillyos-basesystem\n"))
        .and_then(|p| p.lines().find_map(|l| l.strip_prefix("Depends: ")))
        .unwrap_or_default();
    assert!(depends.split(',').any(|dep| dep.trim() == decoder));
    let lock = repo().dvd_packages_lock()?;
    assert!(lock.packages.iter().any(|p| p.package == decoder));
    let config = repo()
        .basesystem()
        .join("usr/lib/environment.d/40-tillyos-magneton-totem.conf");
    assert!(
        read_text(&config)?
            .lines()
            .any(|line| line == "TOTEM_USE_GST_GTKSINK=1")
    );
    Ok(())
}

#[test]
fn magneton_enables_panvk_without_forcing_a_vulkan_driver() -> Result<()> {
    let config = repo()
        .basesystem()
        .join("usr/lib/environment.d/40-tillyos-magneton-panvk.conf");
    let text = read_text(&config)?;
    let settings: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert_eq!(
        settings,
        ["PAN_I_WANT_A_BROKEN_VULKAN_DRIVER=1", "GSK_RENDERER=ngl"]
    );
    Ok(())
}

#[test]
fn panvk_opt_in_preserves_arguments_and_exit_status() -> Result<()> {
    let launcher = repo().basesystem().join("usr/bin/tillyos-panvk");
    let output = Command::new(&launcher)
        .env_remove("PAN_I_WANT_A_BROKEN_VULKAN_DRIVER")
        .args([
            "sh",
            "-c",
            r#"printf '%s\n' "$PAN_I_WANT_A_BROKEN_VULKAN_DRIVER" "$@"; exit 37"#,
            "probe",
            "one argument",
            "--flag",
            "",
        ])
        .output()
        .map_err(io(&launcher))?;
    assert_eq!(output.status.code(), Some(37));
    assert_eq!(output.stdout, b"1\none argument\n--flag\n\n");
    let missing = Command::new(&launcher).output().map_err(io(&launcher))?;
    assert_eq!(missing.status.code(), Some(2));
    Ok(())
}

#[test]
fn basesystem_loads_cpufreq_and_suspends_to_idle() -> Result<()> {
    let base = repo().basesystem();
    let settings = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .map(str::to_owned)
            .collect()
    };
    let modules = read_text(&base.join("usr/lib/modules-load.d/tillyos-magneton-cpufreq.conf"))?;
    assert_eq!(settings(&modules), ["mediatek-cpufreq"]);
    let sleep = read_text(&base.join("usr/lib/systemd/sleep.conf.d/tillyos-magneton.conf"))?;
    assert_eq!(settings(&sleep), ["[Sleep]", "MemorySleepMode=s2idle"]);
    let unit = "tillyos-cros-ec-sleep-timeout.service";
    let service = read_text(&base.join("usr/lib/systemd/system").join(unit))?;
    // 65535 is EC_HOST_SLEEP_TIMEOUT_INFINITE; the unit must run before the
    // suspend it protects, and suspend must require it.
    assert!(service.contains("Before=systemd-suspend.service"));
    assert!(service.contains(
        "ExecStart=/bin/sh -c 'echo 65535 > /sys/kernel/debug/cros_ec/suspend_timeout_ms'"
    ));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let links = read_text(&root.join("debian/tillyos-basesystem.links"))?;
    let link = format!(
        "usr/lib/systemd/system/{unit} usr/lib/systemd/system/systemd-suspend.service.requires/{unit}"
    );
    assert!(links.lines().any(|line| line == link), "{links}");
    let install = read_text(&root.join("debian/tillyos-basesystem.install"))?;
    assert!(
        install
            .lines()
            .any(|line| line == "systems/chromebook_corsola/basesystem/usr /"),
        "{install}"
    );
    Ok(())
}

#[test]
fn basesystem_stops_damon_stat() -> Result<()> {
    let base = repo().basesystem();
    let settings = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .map(str::to_owned)
            .collect()
    };
    let damon = read_text(&base.join("usr/lib/tmpfiles.d/tillyos-magneton-damon.conf"))?;
    // `w` writes only if the parameter exists, so other kernels are unaffected.
    assert_eq!(
        settings(&damon),
        ["w /sys/module/damon_stat/parameters/enabled - - - - N"]
    );
    // The kernel's recommended thrashing protection for desktops without oomd.
    let mglru = read_text(&base.join("usr/lib/tmpfiles.d/tillyos-magneton-mglru.conf"))?;
    assert_eq!(
        settings(&mglru),
        ["w /sys/kernel/mm/lru_gen/min_ttl_ms - - - - 1000"]
    );
    // Equal swap and file cost: zram is cheaper, eMMC swap the same.
    let swap = read_text(&base.join("usr/lib/sysctl.d/60-tillyos-magneton-swap.conf"))?;
    assert_eq!(settings(&swap), ["vm.swappiness = 100"]);
    // systemd-oomd also ends a leak by swap use; Debian leaves that off.
    let oomd = read_text(&base.join("usr/lib/systemd/oomd.conf.d/50-tillyos-magneton.conf"))?;
    assert_eq!(settings(&oomd), ["[OOM]", "SwapUsedLimit=50%"]);
    let root =
        read_text(&base.join("usr/lib/systemd/system/-.slice.d/50-tillyos-magneton-oomd.conf"))?;
    assert_eq!(settings(&root), ["[Slice]", "ManagedOOMSwap=kill"]);
    // Sorted after Debian's 10-oomd-root-slice-defaults.conf, so it wins.
    let control = read_text(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../debian/control"))?;
    assert!(
        control.contains(" systemd-oomd,"),
        "tillyos-basesystem must depend on systemd-oomd"
    );
    Ok(())
}

#[test]
fn basesystem_postinst_disables_modemmanager_once() -> Result<()> {
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let postinst = read_text(&root_dir.join("debian/tillyos-basesystem.postinst"))?;
    let dir = TempDir::new("tillyos-basesystem-modemmanager-")?;
    let root = dir.path();
    let r = root.display().to_string();
    let script = postinst
        .replace(" /etc/", &format!(" {r}/etc/"))
        .replace("=/etc/", &format!("={r}/etc/"))
        .replace(" /usr/local/", &format!(" {r}/usr/local/"))
        .replace("=/usr/lib/systemd/", &format!("={r}/usr/lib/systemd/"))
        .replace("/run/systemd/system", &format!("{r}/run/systemd/system"));
    mock_bin(root, "systemctl", "")?;
    let env = path_env(root);
    let unit = root.join("usr/lib/systemd/system/ModemManager.service");
    let configure = |args: &str| -> Result<Vec<String>> {
        let _ = fs::remove_file(root.join("calls"));
        let (status, stderr) = run("sh", &format!("set -- {args}\n{script}"), &env)?;
        assert_eq!(status, 0, "{stderr}");
        Ok(calls(root)
            .into_iter()
            .filter(|call| call.contains("ModemManager"))
            .collect())
    };

    // Not installed: nothing to disable.
    assert!(configure("configure")?.is_empty());
    mkdirs(root, &["usr/lib/systemd/system"])?;
    write(&unit, "[Unit]\n")?;
    let disable = "systemctl disable ModemManager.service";
    // Installation (in the installer's target: systemd is not running).
    assert_eq!(configure("configure")?, [disable]);
    // Upgrade from 0.5.0 on a running system also stops it.
    mkdirs(root, &["run/systemd/system"])?;
    assert_eq!(
        configure("configure 0.5.0")?,
        [disable, "systemctl stop ModemManager.service"]
    );
    // Later upgrades keep the user's choice.
    assert!(configure("configure 0.5.1")?.is_empty());
    assert!(configure("configure 0.6.0")?.is_empty());
    Ok(())
}

#[test]
fn basesystem_zram_settings_are_a_drop_in() -> Result<()> {
    let systemd = repo().basesystem().join("usr/lib/systemd");
    // systemd-zram-generator owns zram-generator.conf: shipping it too would
    // stop dpkg from installing tillyos-basesystem.
    assert!(!systemd.join("zram-generator.conf").exists());
    let conf = read_text(&systemd.join("zram-generator.conf.d/50-tillyos-magneton.conf"))?;
    for line in [
        "[zram0]",
        "zram-size = min(ram / 2, 4096)",
        "compression-algorithm = zstd",
        "swap-priority = 100",
    ] {
        assert!(conf.lines().any(|l| l == line), "{line} missing: {conf}");
    }
    Ok(())
}

#[test]
fn basesystem_postinst_removes_only_unmodified_installer_copies() -> Result<()> {
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let postinst = read_text(&root_dir.join("debian/tillyos-basesystem.postinst"))?;
    let dir = TempDir::new("tillyos-basesystem-postinst-")?;
    let root = dir.path();
    let r = root.display().to_string();
    let script = postinst
        .replace(" /etc/", &format!(" {r}/etc/"))
        .replace("=/etc/", &format!("={r}/etc/"))
        .replace(" /usr/local/", &format!(" {r}/usr/local/"))
        .replace("=/usr/lib/systemd/", &format!("={r}/usr/lib/systemd/"))
        .replace("/run/systemd/system", &format!("{r}/run/systemd/system"));
    assert!(!script.contains(" /etc/") && !script.contains(" /usr/local/"));
    assert!(!script.contains("=/usr/lib/systemd/"));
    let base = repo().basesystem();
    // Copies the installer wrote that this package ships unchanged.
    let unchanged = [
        (
            "etc/modules-load.d/tillyos-magneton-cpufreq.conf",
            "usr/lib/modules-load.d/tillyos-magneton-cpufreq.conf",
        ),
        (
            "etc/wireplumber/wireplumber.conf.d/90-tillyos-magneton-mic.conf",
            "usr/share/wireplumber/wireplumber.conf.d/90-tillyos-magneton-mic.conf",
        ),
        (
            "usr/local/share/wireplumber/scripts/tillyos-magneton-mic.lua",
            "usr/share/wireplumber/scripts/tillyos-magneton-mic.lua",
        ),
    ];
    mkdirs(
        root,
        &[
            "etc/modules-load.d",
            "etc/wireplumber/wireplumber.conf.d",
            "usr/local/share/wireplumber/scripts",
            "etc/X11/xorg.conf.d",
            "etc/apt/apt.conf.d",
        ],
    )?;
    for (old, packaged) in unchanged {
        let path = root.join(old);
        write(&path, read_text(&base.join(packaged))?)?;
    }
    // The APT setting every released installer left behind, byte for byte
    // as lib/tillyos/debian-sources.sh writes it.
    let no_appstream = root.join("etc/apt/apt.conf.d/99tillyos-installer-no-appstream");
    let mut deferred = String::from("Acquire::Languages \"none\";\n");
    for target in [
        "DEP-11",
        "DEP-11-icons-small",
        "DEP-11-icons",
        "DEP-11-icons-large",
        "DEP-11-icons-hidpi",
        "DEP-11-icons-large-hidpi",
    ] {
        deferred.push_str(&format!(
            "Acquire::IndexTargets::deb::{target}::DefaultEnabled \"false\";\n"
        ));
    }
    write(&no_appstream, &deferred)?;
    let local_apt = root.join("etc/apt/apt.conf.d/99local");
    write(&local_apt, "Acquire::Languages \"none\";\n")?;
    // A locally changed copy stays.
    let changed = root.join("etc/X11/xorg.conf.d/10-tillyos-magneton-display.conf");
    write(&changed, "# local\n")?;
    // The installer's requires link, now dangling (its /etc unit is gone).
    let requires = root.join("etc/systemd/system/systemd-suspend.service.requires");
    fs::create_dir_all(&requires).map_err(io(&requires))?;
    let link = requires.join("tillyos-cros-ec-sleep-timeout.service");
    symlink(
        root.join("etc/systemd/system/tillyos-cros-ec-sleep-timeout.service"),
        &link,
    )
    .map_err(io(&link))?;

    // A fresh configure and a rerun (upgrade).
    for _ in 0..2 {
        let (status, stderr) = run("sh", &format!("set -- configure\n{script}"), &[])?;
        assert_eq!(status, 0, "{stderr}");
        assert!(stderr.contains("keeping locally changed"), "{stderr}");
        for (old, _) in unchanged {
            assert!(!root.join(old).exists(), "{old} was kept");
        }
        assert_eq!(read_text(&changed)?, "# local\n");
        assert!(!no_appstream.exists() && local_apt.exists());
        assert!(fs::symlink_metadata(&link).is_err(), "dangling link kept");
        assert!(!requires.exists() && !root.join("usr/local/share/wireplumber").exists());
    }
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

/// tillyos-basesystem ships the reviewed MT8186 UCM profile and its card
/// link; the installer hook no longer writes unowned copies of them.
#[test]
fn audio_hook_installs_desktop_defaults_and_leaves_the_ucm_profile_to_the_package() -> Result<()> {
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
    assert!(!dir.path().join("target/usr/share/alsa").exists());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let install = read_text(&root.join("debian/tillyos-basesystem.install"))?;
    assert!(install.lines().any(|line| line
        == format!(
            "systems/chromebook_corsola/installer/overlay/usr/share/tillyos/ucm2/{profile}/*.conf \
             usr/share/alsa/ucm2/{profile}/"
        )));
    let links = read_text(&root.join("debian/tillyos-basesystem.links"))?;
    assert!(links.lines().any(|line| line
        == format!(
            "usr/share/alsa/ucm2/{profile}/sof-mt8186-mt6366-rt1019-rt5682s.conf \
             usr/share/alsa/ucm2/conf.d/sof-mt8186_rt10/sof-mt8186_rt1019_rt5682s.conf"
        )));
    let mut confs: Vec<_> = fs::read_dir(source.join(profile))
        .map_err(io(&source))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    confs.sort();
    assert_eq!(
        confs,
        [
            "HiFi.conf",
            "init.conf",
            "sof-mt8186-mt6366-rt1019-rt5682s.conf"
        ]
    );
    assert!(
        read_text(
            &source
                .join(profile)
                .join("sof-mt8186-mt6366-rt1019-rt5682s.conf")
        )?
        .contains("init.conf")
    );
    let hifi = read_text(&source.join(profile).join("HiFi.conf"))?;
    // The speaker is enabled only when its UCM device is selected.
    let boot = read_text(&source.join(profile).join("init.conf"))?;
    assert!(!boot.contains("Speakers Switch") && hifi.contains("Speakers Switch' on"));
    let (_, headphone_and_inputs) = hifi
        .split_once("SectionDevice.\"Headphones\" {")
        .ok_or_else(|| Error::invalid("missing headphone stanza"))?;
    let (headphones, _) = headphone_and_inputs
        .split_once("SectionDevice.\"Headset\" {")
        .ok_or_else(|| Error::invalid("missing headset stanza"))?;
    let (enable, disable) = headphones
        .split_once("\n\tDisableSequence")
        .ok_or_else(|| Error::invalid("missing headphone disable sequence"))?;
    for channel in ["I2S1_CH1 DL1_CH1 Switch", "I2S1_CH2 DL1_CH2 Switch"] {
        assert!(enable.contains(&format!("{channel}' on")));
        assert!(disable.contains(&format!("{channel}' off")));
        assert!(!boot.contains(channel));
    }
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
        "etc/xdg/xfce4/xfconf/xfce-perchannel-xml/xfce4-desktop.xml",
        "usr/local/share/applications/org.gnome.Snapshot.desktop",
    ];
    for file in installed_files {
        assert_eq!(
            read_text(&dir.path().join("target").join(file))?,
            read_text(&desktop.join(file))?,
            "{file}"
        );
    }
    // tillyos-basesystem ships the display and microphone policy; the hook
    // must not leave copies that would hide the packaged files.
    for file in [
        "etc/X11/xorg.conf.d/10-tillyos-magneton-display.conf",
        "etc/wireplumber/wireplumber.conf.d/90-tillyos-magneton-mic.conf",
        "usr/local/share/wireplumber/scripts/tillyos-magneton-mic.lua",
    ] {
        assert!(!dir.path().join("target").join(file).exists(), "{file}");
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
            "tillyos-cros-charge-control-7.3.4+dt1",
            "tillyos-it6505-7.3.4+v9",
            "tillyos-mtk-soundcard-7.3.4+7.3.6fix",
            "tillyos-mtk-svs-7.3.4+cpu1",
            "tillyos-sof-7.3.4+resume1"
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
         unset GTK_MODULES; DEBIAN_FRONTEND={frontend}; export DEBIAN_FRONTEND; DISPLAY=:0; export DISPLAY\n\
         . \"$ROOT/hook\"\necho \"$DEBIAN_FRONTEND|${{DISPLAY-unset}}|${{GTK_MODULES-}}\" >&2"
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
        (0, "gtk|:0|/usr/lib/tillyos/progress-log.so\n".into())
    );
    assert_eq!(read_text(&kmsg)?, "tillyos: installer frontend gtk\n");
    // X exited: newt, and no stale DISPLAY for the text frontend.
    assert_eq!(
        run_frontend_hook(root, "gtk", false, "")?,
        (0, "newt|unset|\n".into())
    );
    // An already chosen text frontend and the live installer are left alone.
    assert_eq!(
        run_frontend_hook(root, "newt", false, "")?,
        (0, "newt|:0|\n".into())
    );
    let live = "LIVE_INSTALLER_MODE=1";
    assert_eq!(
        run_frontend_hook(root, "gtk", false, live)?,
        (0, "gtk|:0|\n".into())
    );

    // X process present but no display socket.
    drop(listener);
    fs::remove_file(&socket).map_err(io(&socket))?;
    assert_eq!(
        run_frontend_hook(root, "gtk", true, "")?,
        (0, "newt|unset|\n".into())
    );
    // Without newt the plain text frontend is used.
    let newt = root.join("usr/lib/cdebconf/frontend/newt.so");
    fs::remove_file(&newt).map_err(io(&newt))?;
    assert_eq!(
        run_frontend_hook(root, "gtk", false, "")?,
        (0, "text|unset|\n".into())
    );
    // Logging is best effort under set -e.
    fs::remove_file(&kmsg).map_err(io(&kmsg))?;
    fs::remove_dir(root.join("dev")).map_err(io(root))?;
    assert_eq!(
        run_frontend_hook(root, "gtk", true, "")?,
        (0, "text|unset|\n".into())
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Coverage guards and the hooks that change what the installer installs.

/// An executable `name` in `root/bin` that records `name args` in
/// `root/calls`, then runs `body`.
fn mock_bin(root: &Path, name: &str, body: &str) -> Result<()> {
    let bin = root.join("bin");
    fs::create_dir_all(&bin).map_err(io(&bin))?;
    let path = bin.join(name);
    write(
        &path,
        format!("#!/bin/sh\necho \"{name} $*\" >>\"$TEST_ROOT/calls\"\n{body}\n"),
    )?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(io(&path))
}

/// `in-target` as Debian's debian-installer-utils has it: the command's
/// stdout goes to the syslog (here `root/in-target-syslog`), not to the
/// caller, unless the first argument is `--pass-stdout`. `body` sees the
/// command's arguments without that flag.
fn mock_in_target(root: &Path, body: &str) -> Result<()> {
    mock_bin(
        root,
        "in-target",
        &format!(
            "run() {{\n{body}\n}}\n\
             if [ \"$1\" = --pass-stdout ]; then shift; run \"$@\"; exit; fi\n\
             run \"$@\" >>\"$TEST_ROOT/in-target-syslog\""
        ),
    )
}

/// PATH with the mocks of `root/bin` first, and TEST_ROOT.
fn path_env(root: &Path) -> Vec<(&'static str, String)> {
    let r = root.display().to_string();
    vec![
        (
            "PATH",
            format!("{r}/bin:{}", std::env::var("PATH").unwrap_or_default()),
        ),
        ("TEST_ROOT", r),
    ]
}

fn calls(root: &Path) -> Vec<String> {
    read_text(&root.join("calls"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn fixture(name: &str) -> Result<String> {
    read_text(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
}

/// Every script the overlay adds to d-i is exercised here: a hook without a
/// test is how the package-manager step and the Software selection could
/// break without any test noticing.
#[test]
fn every_overlay_script_has_a_test() -> Result<()> {
    let tests = read_text(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/overlay.rs"))?;
    let lib = repo().overlay().join("usr/lib");
    let mut untested = Vec::new();
    for relative in tillyos::fsutil::walk(&lib)? {
        if !lib.join(&relative).is_file() {
            continue;
        }
        let name = format!("usr/lib/{}", relative.to_string_lossy().replace('\\', "/"));
        if !tests.contains(&format!("\"{name}\"")) {
            untested.push(name);
        }
    }
    assert!(
        untested.is_empty(),
        "overlay scripts without a test in tests/overlay.rs: {untested:?}"
    );
    Ok(())
}

/// The fixtures are Debian's own files at the versions the DVD carries.
#[test]
fn fixtures_match_the_pinned_debian_packages() -> Result<()> {
    let lock = repo().dvd_packages_lock()?;
    for (package, version, sha256) in [
        (
            "tasksel-data",
            "3.81",
            "d9914ef286d747f04dd630d0eb135573671a51834c77fcef1ae6390c48b4da2b",
        ),
        (
            "xfce4-panel",
            "4.20.4-1",
            "1001b52e19e95175fac111589337838558d3d8dba2ad0a94e124a45e02daaa7e",
        ),
    ] {
        let pinned = lock
            .packages
            .iter()
            .find(|entry| entry.package == package)
            .ok_or_else(|| Error::invalid(format!("{package} is not on the DVD")))?;
        assert_eq!(
            (pinned.version.as_str(), pinned.sha256.as_str()),
            (version, sha256),
            "{package} was re-pinned: refresh tests/fixtures (see its README)"
        );
    }
    Ok(())
}

/// Debian removes the medium's `cdrom:` source in finish-install's
/// 10apt-cdrom-setup; after it, an offline apt-install finds nothing.
#[test]
fn finish_hooks_install_packages_only_while_the_medium_is_a_source() -> Result<()> {
    let dir = repo().overlay().join("usr/lib/finish-install.d");
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir).map_err(io(&dir))? {
        let path = entry.map_err(io(&dir))?.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = read_text(&path)?;
        if text.contains("apt-install") || text.contains("apt-get") {
            assert!(
                name.as_str() < "10apt-cdrom-setup",
                "{name} installs packages after Debian disables the medium"
            );
        }
        names.push(name);
    }
    names.sort();
    // The log writer stops last, after Debian's own hooks.
    assert_eq!(names.last().map(String::as_str), Some("99tillyos-log.sh"));
    for debian in ["94save-logs", "95umount", "97release-dhcp-lease"] {
        assert!("99tillyos-log.sh" > debian);
    }
    Ok(())
}

/// Every package a hook installs by name must be guaranteed on the medium:
/// listed in `policy::DVD_PACKAGES`, which the repository check holds the DVD
/// lock to, or a TillyOS package the medium carries. A package that is there
/// only as another package's dependency can drop out at the next re-pin, and
/// its offline `apt-install` then fails (the pre-pkgsel hook would stop
/// before publishing the Software selection).
#[test]
fn hook_packages_are_guaranteed_on_the_medium() -> Result<()> {
    let lib = repo().overlay().join("usr/lib");
    let medium_tillyos = ["tillyos-apps-common", "shellmate"];
    let mut named = Vec::new();
    for relative in tillyos::fsutil::walk(&lib)? {
        let path = lib.join(&relative);
        if !path.is_file() {
            continue;
        }
        for line in read_text(&path)?.lines() {
            let code = line.split('#').next().unwrap_or_default();
            let Some((_, rest)) = code.split_once("apt-install ") else {
                continue;
            };
            for word in rest.split_whitespace() {
                if word.starts_with("--") {
                    continue;
                }
                let ends_command = word.ends_with(';');
                let word = word.trim_end_matches(';');
                let is_name = word
                    .starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                    && word
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c));
                if !is_name {
                    break;
                }
                named.push(word.to_owned());
                if ends_command {
                    break;
                }
            }
        }
    }
    for expected in ["tasksel", "gpg", "dkms", "alsa-ucm-conf", "shellmate"] {
        assert!(named.iter().any(|name| name == expected), "{named:?}");
    }
    let missing: Vec<_> = named
        .iter()
        .filter(|name| {
            !tillyos::policy::DVD_PACKAGES.contains(&name.as_str())
                && !medium_tillyos.contains(&name.as_str())
        })
        .collect();
    assert!(
        missing.is_empty(),
        "hooks install packages policy::DVD_PACKAGES does not guarantee: {missing:?}"
    );
    Ok(())
}

/// Debian's finish-install.d/95umount unmounts /target, and 94save-logs
/// copies the installer logs into it. A hook that changes /target after them
/// changes nothing on the installed system and fails silently: the AppStream
/// cleanup did that in 0.5.0 and 1.0.0. The cleanup must also follow
/// 10apt-cdrom-setup, whose APT refresh it is there to keep small.
#[test]
fn finish_hooks_change_the_target_only_while_it_is_mounted() -> Result<()> {
    let dir = repo().overlay().join("usr/lib/finish-install.d");
    for entry in fs::read_dir(&dir).map_err(io(&dir))? {
        let path = entry.map_err(io(&dir))?.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if read_text(&path)?.contains("/target") {
            assert!(
                name.as_str() < "94save-logs",
                "{name} changes /target after Debian saves the logs and unmounts it"
            );
        }
    }
    let cleanup = "93tillyos-cleanup.sh";
    assert!(dir.join(cleanup).is_file());
    assert!(cleanup > "10apt-cdrom-setup" && cleanup < "94save-logs");
    Ok(())
}

#[test]
fn cleanup_hook_removes_installation_only_settings_and_restores_debians_tasks() -> Result<()> {
    for with_original in [true, false] {
        let dir = TempDir::new("tillyos-cleanup-")?;
        let root = dir.path();
        mkdirs(
            root,
            &[
                "target/etc/apt/apt.conf.d",
                "target/usr/share/tasksel/descs",
                "target/var/lib/tillyos-apps",
            ],
        )?;
        let conf = root.join("target/etc/apt/apt.conf.d/99tillyos-installer-no-appstream");
        write(&conf, "Acquire::Languages \"none\";\n")?;
        let kept = root.join("target/etc/apt/apt.conf.d/20auto-upgrades");
        write(&kept, "APT::Periodic::Unattended-Upgrade \"1\";\n")?;
        let tasks = root.join("target/usr/share/tasksel/descs/debian-tasks.desc");
        write(&tasks, "Task: shellmate\n")?;
        if with_original {
            write(
                &root.join("target/usr/share/tasksel/descs/debian-tasks.desc.tillyos-original"),
                "Task: gnome-desktop\n",
            )?;
        }
        write(
            &root.join("target/var/lib/tillyos-apps/selection"),
            "tools\n",
        )?;
        mock_bin(root, "logger", "exit 0")?;
        let script = overlay_file("usr/lib/finish-install.d/93tillyos-cleanup.sh")?
            .replace("/target", &format!("{}/target", root.display()));
        let (code, stderr) = run("sh", &script, &path_env(root))?;
        assert_eq!(code, 0, "{stderr}");
        assert!(!conf.exists() && kept.exists());
        let descs: Vec<_> = fs::read_dir(tasks.parent().unwrap_or(root))
            .map_err(io(root))?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(descs, ["debian-tasks.desc"]);
        let expected = if with_original {
            "Task: gnome-desktop\n"
        } else {
            "Task: shellmate\n"
        };
        assert_eq!(read_text(&tasks)?, expected);
        assert!(!root.join("target/var/lib/tillyos-apps").exists());
    }
    Ok(())
}

#[test]
fn installer_preseeds_security_updates_and_skips_package_usage_reporting() -> Result<()> {
    let preseed = overlay_file("preseed.cfg")?;
    let answers: Vec<_> = preseed
        .lines()
        .filter(|line| line.starts_with("d-i pkgsel/update-policy "))
        .collect();
    assert_eq!(
        answers,
        ["d-i pkgsel/update-policy select unattended-upgrades"]
    );
    assert!(
        preseed.lines().any(|line| {
            line == "popularity-contest popularity-contest/participate boolean false"
        })
    );
    assert!(
        !repo()
            .overlay()
            .join("usr/lib/pre-pkgsel.d/19tillyos-update-policy.sh")
            .exists()
    );
    Ok(())
}

/// The hook with the shared Debian sources script in place of its `.` line.
fn with_debian_sources(hook: &str) -> Result<String> {
    let line = ". /usr/lib/tillyos/debian-sources.sh\n";
    let script = overlay_file(hook)?;
    assert!(script.contains(line), "{hook}");
    Ok(script.replace(line, &overlay_file("usr/lib/tillyos/debian-sources.sh")?))
}

/// `in-target` for a reachable archive: every package name is known, and a
/// simulated install plans the same packages with or without the medium's
/// preference, unless `medium-drops-a-package` exists. With
/// `unresolvable-with-medium` or `unresolvable-from-debian`, APT cannot plan
/// the installation with or without the preference.
const CONNECTED_TARGET: &str = r#"case "$*" in
    "--pass-stdout apt-cache pkgnames")
        awk '/^  / { print $1 }' "$TEST_ROOT/target/usr/share/tasksel/descs/debian-tasks.desc.tillyos-original" ;;
    "--pass-stdout apt-get -s"*)
        pin="$TEST_ROOT/target/etc/apt/preferences.d/tillyos-installer-prefer-medium.pref"
        if [ -f "$pin" ]; then
            [ ! -e "$TEST_ROOT/unresolvable-with-medium" ] || exit 100
        else
            [ ! -e "$TEST_ROOT/unresolvable-from-debian" ] || exit 100
        fi
        echo "Inst task-gnome-desktop (3 Debian)"
        [ -f "$pin" ] && [ -e "$TEST_ROOT/medium-drops-a-package" ] || echo "Inst kde-plasma-desktop (5 Debian)" ;;
esac
exit 0"#;

#[test]
fn archive_outage_preserves_preseeded_debian_sources() -> Result<()> {
    let dir = TempDir::new("tillyos-custom-mirror-")?;
    let root = dir.path();
    mkdirs(
        root,
        &[
            "target/usr/share/tasksel/descs",
            "target/etc/apt/sources.list.d",
        ],
    )?;
    write(
        &root.join("target/usr/share/tasksel/descs/debian-tasks.desc"),
        &fixture("debian-tasks.desc")?,
    )?;
    let sources = root.join("target/etc/apt/sources.list.d/debian.sources");
    let custom = "Types: deb\nURIs: https://mirror.example/\nSuites: trixie\nComponents: main\n";
    write(&sources, custom)?;
    mock_bin(root, "apt-install", "exit 0")?;
    mock_bin(root, "in-target", "exit 100")?;
    let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(read_text(&sources)?, custom);
    Ok(())
}

/// Runs the pre-pkgsel hook against Debian's real task list (fixture).
fn run_pre_pkgsel(root: &Path, run_tasksel: bool, profile: &str) -> Result<(i32, String)> {
    let r = root.display().to_string();
    let installer = repo().overlay().join("usr/share/tillyos/installer");
    mock_bin(root, "logger", "exit 0")?;
    mock_bin(root, "log-output", "shift 2; exec \"$@\"")?;
    mock_bin(root, "iw", "exit 1")?;
    mkdirs(root, &["sys/class/net/wlan0/phy80211"])?;
    let script = with_debian_sources("usr/lib/pre-pkgsel.d/10tillyos-apps.sh")?
        .replace("/sys/class/net/", &format!("{r}/sys/class/net/"))
        .replace("/usr/lib/tillyos/iw", "iw")
        .replace("/tmp/tillyos-medium-plan", &format!("{r}/medium-plan"))
        .replace("/target", &format!("{r}/target"))
        .replace(
            ". /usr/share/debconf/confmodule",
            r#"db_input() { :; }
db_go() { :; }
db_get() {
    case "$1" in
        pkgsel/run_tasksel) RET=$TEST_RUN_TASKSEL ;;
        netcfg/enable) RET=true; [ ! -f "$TEST_ROOT/skip" ] || RET=false ;;
        tillyos/profile) RET=$TEST_PROFILE ;;
        debian-installer/locale) RET=de_DE.UTF-8 ;;
    esac
}"#,
        )
        .replace(
            "/usr/share/tillyos/installer",
            &installer.display().to_string(),
        );
    let mut env = path_env(root);
    mock_bin(
        root,
        "debconf-loadtemplate",
        "test -s \"$2\" && test ! -e \"$TEST_ROOT/fail-profile\"",
    )?;
    env.push(("TEST_PROFILE", profile.to_owned()));
    env.push(("TEST_RUN_TASKSEL", run_tasksel.to_string()));
    run_with_installer_grep(&script, &env)
}

/// (Task, Section, other single-line fields, Key packages) per stanza.
fn task_stanzas(desc: &str) -> Vec<(String, String, Vec<String>, Vec<String>)> {
    desc.split("\n\n")
        .filter(|stanza| stanza.contains("Task: "))
        .map(|stanza| {
            let field = |key: &str| {
                stanza
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .unwrap_or_default()
                    .to_owned()
            };
            let mut keys = Vec::new();
            let mut in_key = false;
            for line in stanza.lines() {
                if line.starts_with("Key:") {
                    in_key = true;
                } else if in_key && line.starts_with(' ') {
                    keys.push(line.trim().to_owned());
                } else {
                    in_key = false;
                }
            }
            let tests = stanza
                .lines()
                .filter(|line| line.starts_with("Test-"))
                .map(str::to_owned)
                .collect();
            (field("Task: "), field("Section: "), tests, keys)
        })
        .collect()
}

#[test]
fn returning_to_skip_disables_the_archive_until_finish_install() -> Result<()> {
    let dir = TempDir::new("tillyos-network-retry-")?;
    let root = dir.path();
    mkdirs(root, &["target/usr/share/tasksel/descs"])?;
    let tasks = root.join("target/usr/share/tasksel/descs/debian-tasks.desc");
    write(&tasks, fixture("debian-tasks.desc")?)?;
    mock_bin(root, "apt-install", "exit 0")?;
    mock_bin(root, "in-target", CONNECTED_TARGET)?;
    let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
    assert_eq!(code, 0, "{stderr}");
    let sources = root.join("target/etc/apt/sources.list.d/debian.sources");
    let defaults = read_text(&sources)?;
    assert!(read_text(&tasks)?.contains("Task: kde-desktop"));

    write(&root.join("skip"), "1")?;
    mock_bin(
        root,
        "apt-install",
        r#"test ! -e "$TEST_ROOT/target/etc/apt/sources.list.d/debian.sources""#,
    )?;
    let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
    assert_eq!(code, 0, "{stderr}");
    assert!(!sources.exists());
    assert!(!read_text(&tasks)?.contains("Task: kde-desktop"));
    let finish = with_debian_sources("usr/lib/finish-install.d/09tillyos-debian-sources.sh")?
        .replace("/target", &format!("{}/target", root.display()));
    let (code, stderr) = run("sh", &finish, &path_env(root))?;
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(read_text(&sources)?, defaults);
    Ok(())
}

#[test]
fn skipped_network_never_probes_the_archive_or_offers_downloads() -> Result<()> {
    let dir = TempDir::new("tillyos-network-skip-")?;
    let root = dir.path();
    mkdirs(root, &["target/usr/share/tasksel/descs"])?;
    let tasks = root.join("target/usr/share/tasksel/descs/debian-tasks.desc");
    write(&tasks, fixture("debian-tasks.desc")?)?;
    write(&root.join("skip"), "1")?;
    mock_bin(root, "apt-install", "exit 0")?;
    mock_bin(root, "in-target", "exit 0")?;
    let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
    assert_eq!(code, 0, "{stderr}");
    assert!(
        !calls(root)
            .iter()
            .any(|call| call.starts_with("in-target "))
    );
    // Without a network only the command-line groups on the medium.
    assert_eq!(
        read_text(&root.join("target/var/lib/tillyos-apps/selection"))?,
        "tools\nfiles\nmonitor\n"
    );
    let menu = read_text(&tasks)?;
    assert!(menu.contains("Task: gnome-desktop") && menu.contains("Task: xfce-desktop"));
    assert!(!menu.contains("Task: kde-desktop"));
    Ok(())
}

#[test]
fn online_desktop_defaults_survive_failed_application_questions() -> Result<()> {
    let dir = TempDir::new("tillyos-desktops-")?;
    let root = dir.path();
    mkdirs(root, &["target/usr/share/tasksel/descs"])?;
    let tasks = root.join("target/usr/share/tasksel/descs/debian-tasks.desc");
    write(&tasks, fixture("debian-tasks.desc")?)?;
    write(&root.join("fail-profile"), "")?;
    mock_bin(root, "apt-install", "exit 0")?;
    mock_bin(root, "in-target", "exit 0")?;
    let (code, _) = run_pre_pkgsel(root, true, "Recommended")?;
    assert_ne!(code, 0);
    assert!(
        calls(root)
            .iter()
            .any(|s| s == "iw dev wlan0 set power_save off")
    );
    let menu = read_text(&tasks)?;
    assert!(!menu.contains("Parent: desktop"));
    for (task, test) in [
        ("desktop", "install skip"),
        ("gnome-desktop", "mark show"),
        ("xfce-desktop", "mark show"),
    ] {
        assert!(
            menu.split("\n\n")
                .any(|s| s.starts_with(&format!("Task: {task}\n"))
                    && s.contains(&format!("Test-new-install: {test}")))
        );
    }
    Ok(())
}

#[test]
fn software_selection_offers_online_software_only_with_a_network() -> Result<()> {
    const OFFLINE: [&str; 7] = [
        "desktop",
        "gnome-desktop",
        "laptop",
        "shellmate",
        "ssh-server",
        "standard",
        "xfce-desktop",
    ];
    let debian = fixture("debian-tasks.desc")?;
    let lock = repo().dvd_packages_lock()?;
    let apps = read_text(&repo().root.join("apps/debian/control"))?
        + &read_text(&repo().root.join("shellmate/debian/control"))?;
    for online in [true, false] {
        let dir = TempDir::new("tillyos-pkgsel-")?;
        let root = dir.path();
        mkdirs(root, &["target/usr/share/tasksel/descs"])?;
        let tasks = root.join("target/usr/share/tasksel/descs/debian-tasks.desc");
        write(&tasks, &debian)?;
        mock_bin(root, "apt-install", "exit 0")?;

        // Without the Software selection the hook changes nothing.
        let (code, stderr) = run_pre_pkgsel(root, false, "Recommended")?;
        assert_eq!(code, 0, "{stderr}");
        assert_eq!(read_text(&tasks)?, debian);
        assert!(calls(root).is_empty());

        // Go back after connectivity changes, then repeat the same selection.
        for connected in [!online, online, online] {
            mock_bin(
                root,
                "in-target",
                if connected {
                    CONNECTED_TARGET
                } else {
                    "exit 100"
                },
            )?;
            let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
            assert_eq!(code, 0, "{stderr}");
        }
        assert!(
            calls(root)
                .iter()
                .any(|call| call.starts_with("in-target apt-get") && call.ends_with(" update")),
            "{:?}",
            calls(root)
        );
        // An unreachable archive does not stay a source during the installation.
        let sources = root.join("target/etc/apt/sources.list.d/debian.sources");
        assert_eq!(sources.exists(), online);
        // code adds Microsoft's repository without asking when its source file
        // exists, so long as no source names the repository yet.
        let vscode = read_text(&root.join("target/etc/apt/sources.list.d/vscode.sources"))?;
        assert_eq!(vscode, format!("{VSCODE_PLACEHOLDER}\n"));
        assert!(!vscode.contains("packages.microsoft.com"));
        let pin =
            read_text(&root.join("target/etc/apt/preferences.d/tillyos-installer-held-back.pref"))?;
        assert!(pin.contains("Package: libreoffice*") && pin.contains("Pin-Priority: -1"));
        // tasksel takes what the medium has from it, not newer Debian updates.
        let medium = read_text(
            &root.join("target/etc/apt/preferences.d/tillyos-installer-prefer-medium.pref"),
        )?;
        let rule = format!(
            "Package: *\nPin: release l={}\nPin-Priority: 990\n",
            tillyos::dvd::LABEL
        );
        assert!(medium.contains(&rule), "{medium}");
        if online {
            // The check resolves the offered tasks in the installer's
            // language, KDE Plasma included, and no other language's.
            let plan = calls(root)
                .into_iter()
                .rfind(|call| call.starts_with("in-target --pass-stdout apt-get -s"))
                .unwrap_or_default();
            for key in [
                "task-gnome-desktop",
                "task-kde-desktop",
                "task-german-kde-desktop",
            ] {
                assert!(plan.split(' ').any(|word| word == key), "{key}: {plan}");
            }
            assert!(!plan.contains("task-french"), "{plan}");
            // If the medium's versions would leave out a package, tasksel
            // takes Debian's updates instead.
            write(&root.join("medium-drops-a-package"), "")?;
            let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
            assert_eq!(code, 0, "{stderr}");
            let pin =
                root.join("target/etc/apt/preferences.d/tillyos-installer-prefer-medium.pref");
            assert!(!pin.exists());
            fs::remove_file(root.join("medium-drops-a-package")).map_err(io(root))?;
            // APT failing to plan with the medium's versions drops them;
            // failing only with Debian's keeps them, the only plan that works.
            for (marker, kept) in [
                ("unresolvable-with-medium", false),
                ("unresolvable-from-debian", true),
            ] {
                write(&root.join(marker), "")?;
                let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
                assert_eq!(code, 0, "{stderr}");
                assert_eq!(pin.exists(), kept, "{marker}");
                assert!(!root.join("medium-plan.pref").exists());
                fs::remove_file(root.join(marker)).map_err(io(root))?;
            }
            let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
            assert_eq!(code, 0, "{stderr}");
            assert!(pin.exists());
            assert!(!root.join("medium-plan.pref").exists());
            let leftovers: Vec<_> = fs::read_dir(root)
                .map_err(io(root))?
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with("medium-plan"))
                .collect();
            assert!(leftovers.is_empty(), "{leftovers:?}");
        }

        let result = task_stanzas(&read_text(&tasks)?);
        let mut offered: Vec<&str> = result
            .iter()
            .filter(|(_, section, _, _)| section != "l10n")
            .map(|(task, _, _, _)| task.as_str())
            .collect();
        offered.sort_unstable();
        let mut expected = OFFLINE.to_vec();
        if online {
            expected.push("kde-desktop");
        }
        let selection = root.join("target/var/lib/tillyos-apps/selection");
        if online {
            assert_eq!(
                read_text(&selection)?,
                "chrome\nmailspring\nlocalsend\neditor\nmedia\ndrawing\nvscode\ntools\nfiles\nmonitor\n"
            );
            // Minimal, the only other choice, selects no optional applications.
            let (code, stderr) = run_pre_pkgsel(root, true, "Minimal")?;
            assert_eq!(code, 0, "{stderr}");
            assert_eq!(fs::read_to_string(&selection).unwrap_or_default(), "");
        } else {
            // The command-line groups are on the medium and always installed.
            let offline = tillyos::policy::OFFLINE_COLLECTIONS.map(|group| format!("{group}\n"));
            assert_eq!(read_text(&selection)?, offline.concat());
        }
        expected.sort_unstable();
        assert_eq!(offered, expected, "online={online}");
        // Language support is kept as Debian has it.
        let l10n = |stanzas: &[(String, String, Vec<String>, Vec<String>)]| {
            stanzas
                .iter()
                .filter(|(_, section, _, _)| section == "l10n")
                .count()
        };
        assert_eq!(l10n(&result), l10n(&task_stanzas(&debian)));
        let tests_of = |name: &str| {
            result
                .iter()
                .find(|(task, _, _, _)| task == name)
                .map(|(_, _, tests, _)| tests.clone())
                .unwrap_or_default()
        };
        assert_eq!(tests_of("ssh-server"), ["Test-new-install: mark show"]);
        assert_eq!(tests_of("standard"), ["Test-new-install: install skip"]);
        assert_eq!(tests_of("shellmate"), ["Test-new-install: mark show"]);
        // The common desktop task is installed without a checkbox (language
        // tasks enhance it) and both desktops are selected, without the
        // "..." prefix tasksel gives a task with a Parent.
        assert_eq!(tests_of("desktop"), ["Test-new-install: install skip"]);
        assert_eq!(tests_of("gnome-desktop"), ["Test-new-install: mark show"]);
        assert_eq!(tests_of("xfce-desktop"), ["Test-new-install: mark show"]);
        assert!(!read_text(&tasks)?.contains("Parent: "));

        // The build checks exactly the desktops offered offline, and all that
        // is offered offline is on the medium. Collections are always TillyOS's.
        for (task, section, _, keys) in &result {
            if task == "xfce-desktop" {
                // Once each, although the hook ran twice.
                assert_eq!(keys[0], "task-xfce-desktop");
                assert_eq!(keys[1..], tillyos::dvd::XFCE_EXTRAS);
            }
            if section == "l10n" || task == "kde-desktop" {
                continue;
            }
            for key in keys {
                let on_medium = lock.packages.iter().any(|entry| &entry.package == key)
                    || apps.lines().any(|line| line == format!("Package: {key}"));
                assert!(on_medium, "{task}: {key} is not on the DVD");
            }
        }
    }
    let mut desktops: Vec<String> = OFFLINE
        .iter()
        .filter(|task| task.ends_with("-desktop"))
        .map(|task| format!("task-{task}"))
        .collect();
    desktops.sort();
    let mut checked = tillyos::dvd::DESKTOP_TASKS.to_vec();
    checked.sort_unstable();
    assert_eq!(desktops, checked);
    Ok(())
}

#[test]
fn xfce_panel_hooks_extend_debians_real_default_panel() -> Result<()> {
    let launcher = "/usr/share/tillyos-settings/org.tillyos.Keyboard.desktop";
    let dir = TempDir::new("tillyos-xfce-panel-")?;
    let root = dir.path();
    let panel = root.join("target/etc/xdg/xfce4/panel/default.xml");
    mkdirs(
        root,
        &[
            "target/etc/xdg/xfce4/panel",
            "target/usr/share/xfce4/panel/plugins",
            "target/usr/share/tillyos-settings",
        ],
    )?;
    let debian = fixture("xfce4-panel-default.xml")?;
    write(&panel, &debian)?;
    write(
        &root.join("target/usr/share/xfce4/panel/plugins/pulseaudio.desktop"),
        "",
    )?;
    write(&root.join(format!("target{launcher}")), "")?;
    mock_bin(root, "logger", "exit 0")?;
    let r = root.display().to_string();
    let hooks = [
        "usr/lib/finish-install.d/10tillyos-xfce-volume.sh",
        "usr/lib/finish-install.d/11tillyos-xfce-keyboard.sh",
    ];
    let mut first = String::new();
    for round in 0..2 {
        for hook in hooks {
            let script = overlay_file(hook)?.replace("/target", &format!("{r}/target"));
            let (code, stderr) = run("sh", &script, &path_env(root))?;
            assert_eq!(code, 0, "{hook}: {stderr}");
        }
        let result = read_text(&panel)?;
        if round == 0 {
            first = result;
        } else {
            assert_eq!(result, first, "a rerun changed the panel");
        }
    }
    // Debian's layout is recognised: nothing was skipped.
    assert!(calls(root).is_empty(), "{:?}", calls(root));
    let (_, panel1) = first
        .split_once("<property name=\"panel-1\"")
        .ok_or_else(|| Error::invalid("no panel-1"))?;
    let (panel1, _) = panel1
        .split_once("<property name=\"panel-2\"")
        .ok_or_else(|| Error::invalid("no panel-2"))?;
    let ids: Vec<&str> = panel1
        .lines()
        .filter_map(|line| line.trim().strip_prefix("<value type=\"int\" value=\""))
        .filter_map(|rest| rest.strip_suffix("\"/>"))
        .collect();
    // Keyboard launcher before the clock (8), volume at the end.
    assert_eq!(
        ids,
        [
            "1", "2", "3", "4", "5", "6", "7", "20", "8", "9", "10", "19"
        ]
    );
    assert!(first.contains(
        "<property name=\"plugin-19\" type=\"string\" value=\"pulseaudio\">\n      \
         <property name=\"enable-keyboard-shortcuts\" type=\"bool\" value=\"true\"/>"
    ));
    assert!(first.contains(&format!("<value type=\"string\" value=\"{launcher}\"/>")));
    // Still balanced XML: every open property element is closed.
    let opens = first.matches("<property ").count();
    let empty = first
        .lines()
        .filter(|line| line.trim_start().starts_with("<property ") && line.ends_with("/>"))
        .count();
    assert_eq!(opens - empty, first.matches("</property>").count());

    // Without the volume plugin or the launcher, the panel is left alone.
    write(&panel, &debian)?;
    for name in [
        "target/usr/share/xfce4/panel/plugins/pulseaudio.desktop".to_owned(),
        format!("target{launcher}"),
    ] {
        let path = root.join(name);
        fs::remove_file(&path).map_err(io(&path))?;
    }
    for hook in hooks {
        let script = overlay_file(hook)?.replace("/target", &format!("{r}/target"));
        let (code, stderr) = run("sh", &script, &path_env(root))?;
        assert_eq!(code, 0, "{hook}: {stderr}");
    }
    assert_eq!(read_text(&panel)?, debian);
    Ok(())
}

/// `$(in-target ...)` without `--pass-stdout` is always empty: in-target
/// logs the command's output. On Magneton (2026-12-05) this left LibreOffice
/// uninstalled and the kernel policy unapplied, and the tests passed because
/// their mocks printed to stdout.
#[test]
fn hooks_capture_in_target_output_only_with_pass_stdout() -> Result<()> {
    let overlay = repo().overlay();
    let mut offenders = Vec::new();
    for file in tillyos::fsutil::walk(&overlay)? {
        let path = overlay.join(&file);
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for (number, line) in text.lines().enumerate() {
            for (index, _) in line.match_indices("$(in-target") {
                if !line[index..].starts_with("$(in-target --pass-stdout ") {
                    offenders.push(format!("{}:{}: {line}", file.display(), number + 1));
                }
            }
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
    Ok(())
}

/// The first line of the placeholder VS Code source that
/// pre-pkgsel.d/10tillyos-apps.sh writes and code replaces.
const VSCODE_PLACEHOLDER: &str =
    "# Added by the TillyOS installer: code replaces this file with its repository.";

#[test]
fn vscode_placeholder_never_replaces_an_existing_source() -> Result<()> {
    let dir = TempDir::new("tillyos-pkgsel-vscode-")?;
    let root = dir.path();
    mkdirs(
        root,
        &[
            "target/usr/share/tasksel/descs",
            "target/etc/apt/sources.list.d",
        ],
    )?;
    write(
        &root.join("target/usr/share/tasksel/descs/debian-tasks.desc"),
        fixture("debian-tasks.desc")?,
    )?;
    let vscode = root.join("target/etc/apt/sources.list.d/vscode.sources");
    write(&vscode, "Types: deb\n")?;
    mock_bin(root, "apt-install", "exit 0")?;
    mock_bin(root, "in-target", "exit 0")?;
    let (code, stderr) = run_pre_pkgsel(root, true, "Recommended")?;
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(read_text(&vscode)?, "Types: deb\n");
    Ok(())
}

#[test]
fn vscode_hook_removes_only_the_unused_placeholder() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/04tillyos-vscode.sh")?;
    let written = "Types: deb\nURIs: https://packages.microsoft.com/repos/code\n";
    for (content, kept) in [
        (Some(format!("{VSCODE_PLACEHOLDER}\n")), false),
        (Some(written.to_owned()), true),
        (None, false),
    ] {
        let dir = TempDir::new("tillyos-vscode-")?;
        let root = dir.path();
        mkdirs(root, &["target/etc/apt/sources.list.d"])?;
        let vscode = root.join("target/etc/apt/sources.list.d/vscode.sources");
        if let Some(content) = &content {
            write(&vscode, content)?;
        }
        let r = root.display().to_string();
        let script = original.replace("/target", &format!("{r}/target"));
        let (code, stderr) = run_with_installer_grep(&script, &path_env(root))?;
        assert_eq!(code, 0, "{content:?}: {stderr}");
        assert_eq!(vscode.exists(), kept, "{content:?}");
        if kept {
            assert_eq!(read_text(&vscode)?, written);
        }
    }
    Ok(())
}

#[test]
fn installer_has_progress_messages_for_each_setup_hook() -> Result<()> {
    let templates = overlay_file("usr/share/tillyos/installer/progress.templates")?;
    assert!(
        overlay_file("preseed.cfg")?.contains(
            "debconf-loadtemplate tillyos /usr/share/tillyos/installer/progress.templates"
        )
    );
    for (dir, stage) in [
        ("post-base-installer.d", "base-installer"),
        ("finish-install.d", "finish-install"),
    ] {
        let path = repo().overlay().join("usr/lib").join(dir);
        for entry in fs::read_dir(&path).map_err(io(&path))? {
            let file = entry.map_err(io(&path))?.file_name();
            let hook = file.to_string_lossy();
            let name = hook.trim_start_matches(|c: char| c.is_ascii_digit());
            let key = format!("Template: {stage}/progress/{name}\nType: text\nDescription: ");
            assert!(templates.contains(&key), "missing progress text for {hook}");
        }
    }
    Ok(())
}

#[test]
fn online_apps_hook_isolates_failures_and_skips_unselected_downloads() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/03tillyos-online-apps.sh")?;
    for selected in ["", "chrome\nmedia\n"] {
        let dir = TempDir::new("tillyos-online-apps-")?;
        let root = dir.path();
        mkdirs(
            root,
            &[
                "target/etc/apt/preferences.d",
                "target/var/lib/tillyos-apps",
            ],
        )?;
        let pin = root.join("target/etc/apt/preferences.d/tillyos-installer-held-back.pref");
        write(&pin, "Package: libreoffice*\n")?;
        let medium = root.join("target/etc/apt/preferences.d/tillyos-installer-prefer-medium.pref");
        write(&medium, "Package: *\n")?;
        let selection = root.join("target/var/lib/tillyos-apps/selection");
        write(&selection, selected)?;
        mock_bin(root, "apt-install", "exit 0")?;
        mock_bin(root, "in-target", "exit 100")?;
        mock_bin(root, "log-output", "shift 2; exec \"$@\"")?;
        mock_bin(root, "logger", "exit 0")?;
        mock_bin(root, "db_subst", "exit 0")?;
        mock_bin(root, "db_progress", "exit 1")?;
        let script = original
            .replace("/target", &format!("{}/target", root.display()))
            .replace(". /usr/share/debconf/confmodule", ":")
            .replace("/usr/share/tillyos", r#""$CATALOGUE""#);
        let mut env = path_env(root);
        env.push((
            "CATALOGUE",
            repo()
                .overlay()
                .join("usr/share/tillyos")
                .display()
                .to_string(),
        ));
        let (code, stderr) = run("sh", &script, &env)?;
        assert_eq!(code, 0, "{stderr}");
        assert!(!pin.exists() && !medium.exists());
        let calls = calls(root);
        let actual: Vec<_> = calls
            .iter()
            .filter_map(|call| call.strip_prefix("in-target tillyos-software install "))
            .collect();
        assert_eq!(actual, selected.lines().collect::<Vec<_>>());
        let names: Vec<_> = calls
            .iter()
            .filter_map(|call| call.strip_prefix("db_subst tillyos/progress/application APP "))
            .collect();
        if selected.is_empty() {
            assert!(names.is_empty());
        } else {
            assert_eq!(names, ["Google Chrome", "VLC"]);
            assert_eq!(
                calls
                    .iter()
                    .filter(|call| *call == "db_progress INFO tillyos/progress/application")
                    .count(),
                2
            );
        }
    }
    Ok(())
}

#[test]
fn kernel_policy_hook_hands_the_kernel_to_the_tillyos_metapackage() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/08tillyos-kernel-policy.sh")?;
    for installed in [true, false] {
        let dir = TempDir::new("tillyos-kernel-policy-")?;
        let root = dir.path();
        let pref = root.join("target/etc/apt/preferences.d/tillyos-kernel-backports");
        mkdirs(root, &["target/etc/apt/preferences.d"])?;
        write(&pref, "Package: linux-*\n")?;
        mock_in_target(
            root,
            "case \"$1\" in dpkg-query) printf %s \"$TEST_STATUS\" ;; esac",
        )?;
        mock_bin(root, "log-output", "shift 2; exec \"$@\"")?;
        let r = root.display().to_string();
        let script = original.replace("/target", &format!("{r}/target"));
        let mut env = path_env(root);
        env.push((
            "TEST_STATUS",
            if installed {
                "install ok installed"
            } else {
                "deinstall ok config-files"
            }
            .into(),
        ));
        let (code, stderr) = run_with_installer_grep(&script, &env)?;
        let remove = "in-target apt-get -y remove linux-base-arm64 linux-image-arm64 \
                      linux-modules-arm64 linux-headers-arm64"
            .to_owned();
        if installed {
            assert_eq!(code, 0, "{stderr}");
            assert!(calls(root).contains(&remove), "{:?}", calls(root));
            assert!(!pref.exists(), "bootstrap kernel pin left behind");
        } else {
            // Without the metapackage, Debian's kernel packages must stay.
            assert_ne!(code, 0);
            assert!(!calls(root).contains(&remove));
            assert!(pref.exists());
        }
    }
    Ok(())
}

#[test]
fn audio_hook_installs_shared_ucm_files_and_switches_desktops_to_pipewire() -> Result<()> {
    let original = overlay_file("usr/lib/finish-install.d/09tillyos-desktop-audio.sh")?;
    for session in [
        Some("usr/share/xsessions/xfce.desktop"),
        Some("usr/share/wayland-sessions/plasma.desktop"),
        Some("usr/share/wayland-sessions/gnome.desktop"),
        None,
    ] {
        let dir = TempDir::new("tillyos-desktop-audio-")?;
        let root = dir.path();
        mkdirs(root, &["target"])?;
        if let Some(session) = session {
            let path = root.join("target").join(session);
            fs::create_dir_all(path.parent().unwrap_or(root)).map_err(io(&path))?;
            write(&path, "[Desktop Entry]\n")?;
        }
        mock_bin(root, "apt-install", "exit 0")?;
        let r = root.display().to_string();
        let script = original.replace("/target", &format!("{r}/target"));
        let (code, stderr) = run("sh", &script, &path_env(root))?;
        assert_eq!(code, 0, "{session:?}: {stderr}");
        let mut expected = vec!["apt-install alsa-ucm-conf"];
        if session.is_some() {
            expected.push("apt-install --allow-remove pipewire-audio");
        }
        assert_eq!(calls(root), expected, "{session:?}");
    }
    Ok(())
}

#[test]
fn touchpad_hook_keeps_the_installer_touchpad_settings() -> Result<()> {
    let config = "etc/X11/xorg.conf.d/90-tillyos-touchpad.conf";
    let expected = overlay_file(config)?;
    let dir = TempDir::new("tillyos-touchpad-")?;
    let root = dir.path();
    let source = root.join("installer").join(config);
    mkdirs(root, &["installer/etc/X11/xorg.conf.d"])?;
    write(&source, &expected)?;
    let script = overlay_file("usr/lib/post-base-installer.d/13tillyos-touchpad.sh")?
        .replace("/target", &format!("{}/target", root.display()))
        .replace("cp \"$config\"", "cp \"$TEST_SOURCE\"");
    let env = [("TEST_SOURCE", source.display().to_string())];
    for _ in 0..2 {
        let (code, stderr) = run("sh", &script, &env)?;
        assert_eq!(code, 0, "{stderr}");
        assert_eq!(read_text(&root.join("target").join(config))?, expected);
    }
    fs::remove_file(&source).map_err(io(&source))?;
    let (code, _) = run("sh", &script, &env)?;
    assert_ne!(code, 0, "hook accepted a missing configuration");
    Ok(())
}

#[test]
fn installed_system_gets_debian_sources_once_and_never_fails() -> Result<()> {
    let original = with_debian_sources("usr/lib/finish-install.d/09tillyos-debian-sources.sh")?;
    for case in [
        "offline",
        "ca-certificates-fails",
        "already-present",
        "network-mirror",
        "mirror-options",
        "disabled-mirror",
    ] {
        let dir = TempDir::new("tillyos-debian-sources-")?;
        let root = dir.path();
        mkdirs(root, &["target/etc/apt/sources.list.d"])?;
        let sources = root.join("target/etc/apt/sources.list.d/debian.sources");
        write(
            &root.join("target/etc/apt/sources.list"),
            match case {
                "network-mirror" => "deb http://deb.debian.org/debian/ trixie main\n",
                "mirror-options" => {
                    "  deb\t[arch=arm64 signed-by=/k.gpg]  https://mirror.example/ trixie main\n"
                }
                "disabled-mirror" => "# deb [arch=arm64] https://mirror.example/ trixie main\n",
                _ => "#deb cdrom:[TillyOS 13 Magneton DVD arm64 (Debian trixie)]/ trixie main\n",
            },
        )?;
        if case == "already-present" {
            write(&sources, "kept\n")?;
        }
        mock_bin(
            root,
            "apt-install",
            if case == "ca-certificates-fails" {
                "exit 1"
            } else {
                "exit 0"
            },
        )?;
        mock_bin(root, "logger", "exit 0")?;
        let r = root.display().to_string();
        let script = original.replace("/target", &format!("{r}/target"));
        let (code, stderr) = run("sh", &script, &path_env(root))?;
        assert_eq!(code, 0, "{case}: {stderr}");
        match case {
            "already-present" => assert_eq!(read_text(&sources)?, "kept\n"),
            "network-mirror" | "mirror-options" => assert!(!sources.exists(), "{case}"),
            _ => {
                let text = read_text(&sources)?;
                assert!(calls(root).contains(&"apt-install ca-certificates".to_owned()));
                let stanzas: Vec<&str> = text.trim_end().split("\n\n").collect();
                let keyring = "Signed-By: /usr/share/keyrings/debian-archive-keyring.gpg";
                assert_eq!(
                    stanzas,
                    [
                        format!(
                            "Types: deb\nURIs: https://deb.debian.org/debian/\n\
                             Suites: trixie trixie-updates\nComponents: main non-free-firmware\n{keyring}"
                        ),
                        format!(
                            "Types: deb\nURIs: https://security.debian.org/debian-security/\n\
                             Suites: trixie-security\nComponents: main non-free-firmware\n{keyring}"
                        ),
                    ],
                    "{case}"
                );
            }
        }
        // The installer defers these indexes even with a preconfigured mirror.
        let conf = root.join("target/etc/apt/apt.conf.d/99tillyos-installer-no-appstream");
        let text = read_text(&conf)?;
        assert!(
            text.lines()
                .any(|line| line == r#"Acquire::Languages "none";"#)
        );
        for target in ["DEP-11", "DEP-11-icons", "DEP-11-icons-large"] {
            assert!(
                text.lines().any(|line| line
                    == format!("Acquire::IndexTargets::deb::{target}::DefaultEnabled \"false\";")),
                "{text}"
            );
        }
        let remove = overlay_file("usr/lib/finish-install.d/93tillyos-cleanup.sh")?
            .replace("/target", &format!("{r}/target"));
        let (code, stderr) = run("sh", &remove, &path_env(root))?;
        assert_eq!(code, 0, "{stderr}");
        assert!(!conf.exists());
    }
    Ok(())
}

#[test]
fn dvd_medium_hook_mounts_only_the_booted_package_partition() -> Result<()> {
    let original = overlay_file("usr/lib/tillyos/dvd-medium.sh")?;
    for case in ["found", "other-disk", "wrong-partition", "not-tillyos"] {
        let dir = TempDir::new("tillyos-dvd-medium-")?;
        let root = dir.path();
        fake_system(root, &["sda1", "sda2"], &format!("{GUID} quiet"))?;
        let r = root.display().to_string();
        if case != "not-tillyos" {
            mkdirs(root, &["cdrom/.disk"])?;
            write(&root.join("cdrom/.disk/info"), "TillyOS 13 Magneton DVD")?;
            mkdirs(root, &["cdrom/dists/trixie"])?;
            write(
                &root.join("cdrom/dists/trixie/Release"),
                "Suite: stable\nCodename: trixie\n",
            )?;
        }
        // Only the mount point, not the cdrom-detect/... question names.
        let script = localise(&original, root)?.replace(" /cdrom", &format!(" {r}/cdrom"));
        write(&root.join("medium.sh"), script)?;
        let mut env = mock_env(root, case, format!("{r}/dev/sda1"));
        // An ISO 9660 partition on another disk is never used.
        env.push((
            "ISO9660",
            match case {
                "other-disk" => format!("{r}/dev/sdb1"),
                "wrong-partition" => format!("{r}/dev/sda1"),
                _ => format!("{r}/dev/sdb1\n{r}/dev/sda2"),
            },
        ));
        env.push(("SCRIPT", format!("{r}/medium.sh")));
        let harness = format!(
            "{MOCKS}modprobe() {{ :; }}\nsleep() {{ :; }}\n\
             debconf-set() {{ printf '%s\\n' \"$*\" >>\"$LOG.debconf\"; }}\n\
             anna-install() {{ printf '%s\\n' \"$*\" >>\"$LOG.anna\"; }}\nsource \"$SCRIPT\"\n"
        );
        let (code, stderr) = run("bash", &harness, &env)?;
        assert_eq!(
            code, 0,
            "{case}: never fails, cdrom-detect still searches: {stderr}"
        );
        let debconf = read_text(&root.join("writes.debconf")).unwrap_or_default();
        let mounted = read_text(&root.join("writes.mount")).unwrap_or_default();
        let queued = read_text(&root.join("writes.anna")).unwrap_or_default();
        match case {
            "found" => {
                // cdrom-detect exits early on a mounted /cdrom, so the hook
                // queues what cdrom-detect's last step would: without
                // apt-cdrom-setup, "Configure the package manager" fails.
                assert_eq!(
                    queued.lines().collect::<Vec<_>>(),
                    [
                        "apt-mirror-setup",
                        "apt-cdrom-setup",
                        "eject-udeb",
                        "trixie-support"
                    ],
                    "{queued}"
                );
                assert_eq!(
                    debconf.lines().collect::<Vec<_>>(),
                    [
                        format!("cdrom-detect/cdrom_device {r}/dev/sda2"),
                        "cdrom-detect/cdrom_fs iso9660".to_owned(),
                        "cdrom-detect/hybrid true".to_owned(),
                    ]
                );
                assert!(mounted.contains(&format!("{r}/dev/sda2")), "{mounted}");
                assert!(mounted.contains("ro,exec"), "{mounted}");
            }
            "other-disk" | "wrong-partition" => {
                assert!(
                    mounted.is_empty() && debconf.is_empty() && queued.is_empty(),
                    "{mounted}{debconf}{queued}"
                );
            }
            _ => {
                // Mounted, found not to be a TillyOS medium, unmounted again.
                assert!(debconf.is_empty() && queued.is_empty(), "{debconf}{queued}");
                assert!(read_text(&root.join("writes.umount")).is_ok());
            }
        }
    }
    Ok(())
}

#[test]
fn installed_keyboard_guard_retries_only_an_unbound_ec() -> Result<()> {
    let source = include_str!("../../../kernel/magneton-keyboard-ready.sh");
    for (board, bound, input, recovers, retry, success) in [
        ("linux,dummy-virt", false, false, false, false, true),
        ("google,steelix", true, true, false, false, true),
        ("google,steelix", true, false, false, false, false),
        ("google,steelix", false, false, true, true, true),
        ("google,steelix", false, false, false, true, false),
    ] {
        let dir = TempDir::new("tillyos-keyboard-guard-")?;
        let root = dir.path();
        let ec = "sys/devices/platform/soc/11010000.spi/spi_master/spi0/spi0.0";
        let parent = "sys/bus/platform/drivers/mtk-spi";
        mkdirs(
            root,
            &[
                ec,
                parent,
                "proc/device-tree",
                "proc/bus/input",
                "sys/bus/spi/devices",
            ],
        )?;
        mkdirs(root, &["dev"])?;
        let spi = root.join(parent);
        let child = root.join(ec);
        symlink(&child, root.join("sys/bus/spi/devices/spi0.0")).map_err(io(root))?;
        symlink(
            root.join("sys/devices/platform/soc/11010000.spi"),
            spi.join("11010000.spi"),
        )
        .map_err(io(root))?;
        if bound {
            symlink("cros-ec-spi", child.join("driver")).map_err(io(root))?;
        }
        write(&spi.join("bind"), "")?;
        write(&spi.join("unbind"), "")?;
        write(
            &root.join("proc/device-tree/compatible"),
            format!("{board}\0"),
        )?;
        write(
            &root.join("proc/bus/input/devices"),
            if input { "N: Name=\"cros_ec\"\n" } else { "" },
        )?;
        let mock = r#"sleep() {
            if [ "$RECOVER" = true ] && [ -s "$SPI/bind" ] && [ ! -L "$CHILD/driver" ]; then
                ln -s cros-ec-spi "$CHILD/driver"
                echo 'N: Name="cros_ec"' >"$INPUT"
            fi
        }"#;
        let (code, log) = run(
            "sh",
            &format!("{mock}\n{}", localise(source, root)?),
            &[
                ("RECOVER", recovers.to_string()),
                ("SPI", spi.display().to_string()),
                ("CHILD", child.display().to_string()),
                (
                    "INPUT",
                    root.join("proc/bus/input/devices").display().to_string(),
                ),
            ],
        )?;
        assert_eq!(code == 0, success, "{log}");
        assert_eq!(log.matches("Retrying").count(), usize::from(retry));
        for action in ["bind", "unbind"] {
            assert_eq!(
                read_text(&spi.join(action))?.trim(),
                if retry { "11010000.spi" } else { "" }
            );
        }
    }
    Ok(())
}

#[test]
fn magneton_dtb_kernel_hooks_never_fail_and_fall_back_to_the_kernels_device_trees() -> Result<()> {
    let postinst = include_str!("../../../kernel/magneton-dtb-postinst");
    let postrm = include_str!("../../../kernel/magneton-dtb-postrm");
    for (hook, fails, expected) in [
        (postinst, false, "hardware magneton-dtb 7.3.4+deb13-arm64\n"),
        (
            postinst,
            true,
            "hardware magneton-dtb 7.3.4+deb13-arm64\nhardware magneton-dtb --remove 7.3.4+deb13-arm64\n",
        ),
        (
            postrm,
            false,
            "hardware magneton-dtb --remove 7.3.4+deb13-arm64\n",
        ),
        (
            postrm,
            true,
            "hardware magneton-dtb --remove 7.3.4+deb13-arm64\n",
        ),
    ] {
        let dir = TempDir::new("tillyos-dtb-hook-")?;
        let root = dir.path();
        let tool = root.join("tillyos");
        let log = root.join("calls");
        write(
            &tool,
            format!(
                "#!/bin/sh\necho \"$*\" >>'{}'\n[ \"$FAIL\" = false ] || exit 1\necho updated\n",
                log.display()
            ),
        )?;
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).map_err(io(&tool))?;
        let script = hook.replace("/usr/bin/tillyos", &tool.display().to_string());
        let output = Command::new("sh")
            .arg("-c")
            .arg(script)
            .arg("hook")
            .arg("7.3.4+deb13-arm64")
            .arg("/boot/vmlinuz-7.3.4+deb13-arm64")
            .env("FAIL", fails.to_string())
            .output()
            .map_err(io(Path::new("sh")))?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{stderr}");
        assert!(output.stdout.is_empty(), "hooks must not print to stdout");
        assert_eq!(read_text(&log)?, expected);
        assert_eq!(
            stderr.contains("using the kernel's device trees"),
            fails && hook == postinst,
            "{stderr}"
        );
    }
    Ok(())
}
