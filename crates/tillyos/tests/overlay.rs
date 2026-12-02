//! Debian Installer overlay policy and hook behaviour. Hooks run under sh/bash
//! with every device-touching command mocked; no real disks are involved.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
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
    repo().firmware_lock()?;
    let audio = overlay_file("etc/modprobe.d/magneton-audio-disabled.conf")?;
    assert!(audio.contains("install snd /bin/false"));
    assert!(audio.contains("install snd_sof_mt8186 /bin/false"));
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

#[test]
fn medium_guard_protects_only_the_identified_medium() -> Result<()> {
    let original = overlay_file("usr/lib/partman/init.d/01tillyos-media.sh")?;
    for case in ["valid", "missing", "ambiguous", "probe-failed"] {
        let dir = TempDir::new("tillyos-guard-")?;
        let root = dir.path();
        mkdirs(
            root,
            &[
                "dev",
                "sys/class/block",
                "sys/block",
                "devices/block/sda/sda1",
                "devices/block/sda/sda2",
                "devices/block/sdb",
            ],
        )?;
        for name in ["sda", "sda1", "sda2", "sdb"] {
            write(&root.join("dev").join(name), b"")?;
        }
        for name in ["sda1", "sda2"] {
            write(
                &root.join("devices/block/sda").join(name).join("partition"),
                b"1",
            )?;
        }
        for name in ["sda", "sda1", "sda2", "sdb"] {
            let target: PathBuf = if name.starts_with("sda") && name.len() == 4 {
                root.join("devices/block/sda").join(name)
            } else {
                root.join("devices/block").join(name)
            };
            let link = root.join("sys/class/block").join(name);
            symlink(&target, &link).map_err(io(&link))?;
        }
        for name in ["sda", "sdb"] {
            let link = root.join("sys/block").join(name);
            symlink(root.join("devices/block").join(name), &link).map_err(io(&link))?;
        }
        let cmdline = if case == "missing" {
            "quiet"
        } else {
            "kern_guid=ABCDEF01-2345-6789-ABCD-0123456789AB quiet"
        };
        write(&root.join("cmdline"), cmdline)?;
        let r = root.display().to_string();
        let script = original
            .replace("/proc/cmdline", &format!("{r}/cmdline"))
            .replace("/run/tillyos-install-medium", &format!("{r}/medium"))
            .replace("/sys/class/block", &format!("{r}/sys/class/block"))
            .replace("/sys/block", &format!("{r}/sys/block"))
            .replace("/dev/", &format!("{r}/dev/"));
        write(&root.join("guard.sh"), script)?;
        let mut matches = format!("{r}/dev/sda1");
        if case == "ambiguous" {
            matches += &format!("\n{r}/dev/sdb");
        }
        // Every command that could write is mocked.
        let harness = r#"set -eu
function [ { if [[ $1 == -b ]]; then test -f "$2"; else builtin [ "$@"; fi; }
udevadm() { :; }
logger() { :; }
blkid() {
    if [[ $CASE == probe-failed || $2 != PARTUUID=abcdef01-2345-6789-abcd-0123456789ab ]]; then return 2; fi
    printf '%s\n' "$MATCHES"
}
blockdev() { if [[ $1 == --getro ]]; then echo 1; else printf '%s\n' "$2" >>"$LOG"; fi; }
source "$GUARD"
"#;
        let (code, stderr) = run(
            "bash",
            harness,
            &[
                ("CASE", case.into()),
                ("MATCHES", matches),
                ("LOG", format!("{r}/writes")),
                ("GUARD", format!("{r}/guard.sh")),
            ],
        )?;
        assert_eq!(
            code,
            if case == "valid" { 0 } else { 1 },
            "{case}: {stderr}"
        );
        let protected = read_text(&root.join("writes")).unwrap_or_default();
        let expected: Vec<String> = if case == "valid" {
            ["sda", "sda1", "sda2"]
                .iter()
                .map(|n| format!("{r}/dev/{n}"))
                .collect()
        } else {
            vec![]
        };
        assert_eq!(protected.lines().collect::<Vec<_>>(), expected, "{case}");
        if case == "valid" {
            assert_eq!(
                read_text(&root.join("medium"))?.trim(),
                format!("{r}/dev/sda")
            );
        }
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
fn target_hook_installs_pinned_local_firmware_and_audio_policy() -> Result<()> {
    let original = overlay_file("usr/lib/post-base-installer.d/05tillyos-audio.sh")?;
    for fail in [false, true] {
        let dir = TempDir::new("tillyos-target-hook-")?;
        let root = dir.path();
        mkdirs(
            root,
            &["target/tmp", "installer/etc/modprobe.d", "firmware", "bin"],
        )?;
        let policy = "install snd /bin/false\n";
        let installer_policy = root.join("installer/etc/modprobe.d/magneton-audio-disabled.conf");
        write(&installer_policy, policy)?;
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
            .replace(
                "/etc/modprobe.d/magneton-audio-disabled.conf",
                &installer_policy.display().to_string(),
            )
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
        assert_eq!(
            read_text(&root.join("target/etc/modprobe.d/magneton-audio-disabled.conf"))?,
            policy
        );
        let leftovers = fs::read_dir(root.join("target/tmp"))
            .map_err(io(root))?
            .count();
        assert_eq!(leftovers, 0, "temporary firmware copy left in target");
    }
    Ok(())
}

#[test]
fn target_gets_upstream_steelix_dt_compatible_override() -> Result<()> {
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
        .replace("/target", &format!("{r}/target"))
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
    Ok(())
}
