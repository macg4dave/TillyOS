//! TillyOS Settings: Chromebook hardware settings for TillyOS.
//!
//! Started with no arguments it opens the settings window as the user. The
//! window changes system settings by running this same program through
//! `pkexec` with one fixed subcommand (see [`privileged`]); nothing else runs
//! as root.

mod app;
mod keyboard;
mod privileged;
mod ui;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        return privileged::run(&args);
    }
    match app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tillyos-settings: {error}");
            ExitCode::FAILURE
        }
    }
}
