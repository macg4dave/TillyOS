//! The only code that runs as root.
//!
//! The window asks for a change by running this program again through
//! `pkexec` as `tillyos-settings <area> <setting> <value>`. The area is the
//! first argument so polkit can give each area its own action and password
//! policy (`exec.argv1` in `data/org.tillyos.settings.policy`): keyboard
//! changes and reading the firmware settings need no password from the user
//! at the machine; firmware changes need an administrator's password.
//! Arguments are matched exactly against closed sets, so the root side
//! accepts nothing it does not already know.

use std::path::Path;
use std::process::ExitCode;

use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

use crate::firmware::{self, FirmwareChange, FirmwareSettings};
use crate::keyboard::{ChromebookKeyboard, KeyboardChange};

/// The areas' first arguments; the polkit actions match them.
const KEYBOARD: &str = "keyboard";
const FIRMWARE: &str = "firmware";
const FIRMWARE_STATUS: &str = "firmware-status";

/// A change the window can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Keyboard(KeyboardChange),
    Firmware(FirmwareChange),
}

/// Ask polkit to apply `change` as root. Blocks until it finishes (including
/// any password prompt), so call it off the UI thread.
pub(crate) fn request(change: Change) -> Result<()> {
    let (area, args) = match change {
        Change::Keyboard(change) => (KEYBOARD, change.as_args()),
        Change::Firmware(change) => (FIRMWARE, change.as_args()),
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
    Ok(Cmd::new("pkexec").arg(program))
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
         firmware-status]",
    )
}

fn apply_keyboard(change: KeyboardChange) -> Result<()> {
    ChromebookKeyboard::discover(Path::new("/sys"))?
        .ok_or_else(|| Error::invalid("this machine has no Chromebook keyboard"))?
        .apply(change)
}
