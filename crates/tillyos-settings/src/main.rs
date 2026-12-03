//! TillyOS Settings: Chromebook hardware settings for TillyOS.
//!
//! - No arguments: the settings window, as the user.
//! - `keyboard status`: a read-only report for desktop integrations such as
//!   the GNOME Shell extension, as the user.
//! - Anything else: a change, run as root through `pkexec` (see
//!   [`privileged`]); nothing else runs as root.

mod app;
mod keyboard;
mod privileged;
mod top_bar;
mod ui;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [] => app::run().map_err(|error| error.to_string()),
        [area, command] if area == "keyboard" && command == "status" => print_status(),
        _ => return privileged::run(&args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tillyos-settings: {error}");
            ExitCode::FAILURE
        }
    }
}

fn print_status() -> Result<(), String> {
    let report = keyboard::ChromebookKeyboard::discover(Path::new("/sys"))
        .and_then(|keyboard| keyboard::status_report(keyboard.as_ref()))
        .map_err(|error| error.to_string())?;
    print!("{report}");
    Ok(())
}
