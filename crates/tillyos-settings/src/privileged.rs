//! The only code that runs as root.
//!
//! The window asks for a change by running this program again through
//! `pkexec` as `tillyos-settings <area> <setting> <value>`. The area is the
//! first argument so polkit can give each area its own action and password
//! policy (`exec.argv1` in `data/org.tillyos.settings.policy`); keyboard
//! changes need no password from the user at the machine. Arguments are
//! matched exactly against closed sets, so the root side accepts nothing it
//! does not already know.

use std::path::Path;
use std::process::ExitCode;

use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

use crate::keyboard::{ChromebookKeyboard, KeyboardChange};

/// The keyboard area's first argument; the polkit action matches it.
const KEYBOARD: &str = "keyboard";

/// Ask polkit to apply `change` as root. Blocks until it finishes (including
/// any password prompt), so call it off the UI thread.
pub(crate) fn request(change: KeyboardChange) -> Result<()> {
    let program = std::env::current_exe().map_err(|e| Error::Command {
        program: "tillyos-settings".into(),
        detail: format!("cannot find own executable: {e}"),
    })?;
    Cmd::new("pkexec")
        .arg(program)
        .arg(KEYBOARD)
        .args(change.as_args())
        .run()
}

/// Entry point for the root side.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let change = match args {
        [area, setting, value] if area == KEYBOARD => KeyboardChange::from_args(setting, value),
        _ => None,
    };
    let result = match change {
        Some(change) => apply(change),
        None => Err(Error::invalid(
            "usage: tillyos-settings [keyboard top-row media|function | \
             keyboard search-key search|caps-lock]",
        )),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tillyos-settings: {error}");
            ExitCode::FAILURE
        }
    }
}

fn apply(change: KeyboardChange) -> Result<()> {
    ChromebookKeyboard::discover(Path::new("/sys"))?
        .ok_or_else(|| Error::invalid("this machine has no Chromebook keyboard"))?
        .apply(change)
}
