//! The only code that runs as root.
//!
//! The window asks for a change by running this program again through
//! `pkexec` as `tillyos-settings <area> <setting> <value>`. The area is the
//! first argument so polkit can give each area its own action and password
//! policy (`exec.argv1` in `data/org.tillyos.settings.policy`): keyboard
//! changes and reading the firmware settings need no password from the user
//! at the machine; firmware changes need an administrator's password.
//! Power profiles also run here from systemd units at boot, after resume
//! and when power-profiles-daemon changes (`power restore`, `power sync`).
//! Arguments are matched exactly against closed sets, so the root side
//! accepts nothing it does not already know.

use std::process::ExitCode;
use std::{fs, path::Path};

#[cfg(target_os = "linux")]
use tillyos::error::IoContext;
use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

use crate::firmware::{self, FirmwareChange, FirmwareSettings};
use crate::keyboard::{ChromebookKeyboard, KeyboardChange};
use crate::power::{self, Profile};

/// The areas' first arguments; the polkit actions match them.
const KEYBOARD: &str = "keyboard";
const FIRMWARE: &str = "firmware";
const FIRMWARE_STATUS: &str = "firmware-status";
const POWER: &str = "power";

/// A change the window can ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    Keyboard(KeyboardChange),
    Firmware(FirmwareChange),
    Power(Profile),
    Automatic,
    PowerDefault(String, Profile),
    ResetDefaults,
}

/// Ask polkit to apply `change` as root. Blocks until it finishes (including
/// any password prompt), so call it off the UI thread.
pub(crate) fn request(change: Change) -> Result<()> {
    let (area, args) = match change {
        Change::Keyboard(change) => (KEYBOARD, change.as_args()),
        Change::Firmware(change) => (FIRMWARE, change.as_args()),
        Change::Power(profile) => (POWER, ["set", profile.as_str()]),
        Change::PowerDefault(key, profile) => {
            return pkexec()?
                .args([POWER, "defaults", &key, profile.as_str()])
                .run();
        }
        Change::ResetDefaults => return pkexec()?.args([POWER, "defaults", "reset", "all"]).run(),
        Change::Automatic => (POWER, ["set", "automatic"]),
    };
    pkexec()?.arg(area).args(args).run()
}

/// Read the firmware settings as root. Blocks; call it off the UI thread.
pub(crate) fn firmware_status() -> Result<FirmwareSettings> {
    firmware::parse_status(&pkexec()?.arg(FIRMWARE_STATUS).text()?)
}

fn pkexec() -> Result<Cmd> {
    let program = std::env::current_exe().map_err(|e| Error::Command {
        program: "tillyos-settings".into(),
        detail: format!("cannot find own executable: {e}"),
    })?;
    Ok(Cmd::new("pkexec").arg(replaced_executable(program)))
}

/// After a package upgrade replaces the running binary, Linux names it
/// `<path> (deleted)`. The upgraded program at `<path>` is the one polkit's
/// `exec.path` annotation names, and it accepts the same arguments.
fn replaced_executable(program: std::path::PathBuf) -> std::path::PathBuf {
    match program.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
        Some(path) => path.into(),
        None => program,
    }
}

/// Entry point for the root side.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let result = match args {
        [area, setting, value] if area == KEYBOARD => KeyboardChange::from_args(setting, value)
            .ok_or_else(usage)
            .and_then(apply_keyboard),
        [area, setting, value] if area == FIRMWARE => FirmwareChange::from_args(setting, value)
            .ok_or_else(usage)
            .and_then(firmware::apply),
        [area] if area == FIRMWARE_STATUS => firmware::read().map(|settings| {
            print!("{}", firmware::status_report(settings));
        }),
        [area, rest @ ..] if area == POWER => power::run_root(rest),
        _ => Err(usage()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tillyos-settings: {error}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> Error {
    Error::invalid(
        "usage: tillyos-settings [keyboard top-row media|function | \
         keyboard search-key search|caps-lock | \
         firmware external-boot on|off | firmware default-boot internal|external | \
         firmware-status | power set automatic|turbo|normal|balanced|extreme | \
         power boot | power restore | power sync | power reset]",
    )
}

fn apply_keyboard(change: KeyboardChange) -> Result<()> {
    let _lock = lock_at(Path::new("/run/tillyos-keyboard.lock"))?;
    ChromebookKeyboard::discover(Path::new("/sys"))?
        .ok_or_else(|| Error::invalid("this machine has no Chromebook keyboard"))?
        .apply(change)
}

/// Serialize a hardware transaction across privileged helper processes.
#[cfg(target_os = "linux")]
pub(crate) fn lock_at(path: &Path) -> Result<fs::File> {
    use rustix::fs::{FlockOperation, Mode, OFlags, flock, open};

    let fd = open(
        path,
        OFlags::CREATE | OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(std::io::Error::from)
    .at(path)?;
    flock(&fd, FlockOperation::LockExclusive)
        .map_err(std::io::Error::from)
        .at(path)?;
    Ok(fd.into())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn lock_at(_: &Path) -> Result<fs::File> {
    Err(Error::invalid("hardware settings require Linux"))
}

#[cfg(test)]
mod exe_tests {
    use super::replaced_executable;
    use std::path::PathBuf;

    #[test]
    fn an_upgraded_binary_is_run_from_its_installed_path() {
        assert_eq!(
            replaced_executable("/usr/bin/tillyos-settings (deleted)".into()),
            PathBuf::from("/usr/bin/tillyos-settings")
        );
        assert_eq!(
            replaced_executable("/usr/bin/tillyos-settings".into()),
            PathBuf::from("/usr/bin/tillyos-settings")
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use rustix::fs::{FlockOperation, flock};
    use rustix::io::Errno;
    use tillyos::fsutil::TempDir;

    #[test]
    fn lock_is_held_until_the_transaction_handle_is_dropped() -> Result<()> {
        let dir = TempDir::new("tillyos-hardware-lock-")?;
        let path = dir.path().join("settings.lock");
        let lock = lock_at(&path)?;
        let other = fs::File::open(&path).at(&path)?;
        assert_eq!(
            flock(&other, FlockOperation::NonBlockingLockExclusive),
            Err(Errno::WOULDBLOCK)
        );
        drop(lock);
        assert_eq!(
            flock(&other, FlockOperation::NonBlockingLockExclusive),
            Ok(())
        );
        Ok(())
    }
}
