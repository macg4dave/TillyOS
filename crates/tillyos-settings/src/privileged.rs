//! The only code that runs as root.
//!
//! The window asks for a change by running this program again through
//! `pkexec` with a fixed subcommand. Arguments are matched exactly against
//! closed sets, so the root side accepts nothing it does not already know.

use std::path::Path;
use std::process::ExitCode;

use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

use crate::top_row::{TopRowKeyboard, TopRowMode};

const SET_TOP_ROW: &str = "set-top-row";

/// Ask polkit to run `set-top-row <mode>` as root. Blocks until it finishes,
/// so call it off the UI thread.
pub(crate) fn request_top_row(mode: TopRowMode) -> Result<()> {
    let program = std::env::current_exe().map_err(|e| Error::Command {
        program: "tillyos-settings".into(),
        detail: format!("cannot find own executable: {e}"),
    })?;
    Cmd::new("pkexec")
        .arg(program)
        .args([SET_TOP_ROW, mode.as_arg()])
        .run()
}

/// Entry point for the root side.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let result = match args {
        [command, mode] if command == SET_TOP_ROW => match TopRowMode::from_arg(mode) {
            Some(mode) => set_top_row(mode),
            None => Err(usage()),
        },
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

fn set_top_row(mode: TopRowMode) -> Result<()> {
    TopRowKeyboard::discover(Path::new("/sys"))?
        .ok_or_else(|| Error::invalid("this machine has no Chromebook top-row keyboard"))?
        .apply(mode)
}

fn usage() -> Error {
    Error::invalid("usage: tillyos-settings [set-top-row media|function]")
}
