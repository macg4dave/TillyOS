//! TillyOS Settings: Chromebook hardware settings for TillyOS.
//!
//! - No arguments: the settings window, as the user.
//! - `first-run`: the first-run wizard, once per user and desktop (see
//!   [`first_run`]).
//! - `keyboard status`: a read-only report for desktop integrations such as
//!   the GNOME Shell extension, as the user.
//! - `power status` and `power measure`: power profile diagnostics, as the
//!   user (see [`power`]).
//! - `power watch` and `power choose`: the battery and power mode for desktop
//!   indicators, and changing the mode from one, as the user.
//! - `autostart update`: KDE-only copies of KDE's background services'
//!   autostart entries, from the package's dpkg trigger as root (see
//!   [`autostart`]).
//! - Anything else: a change, run as root through `pkexec` (see
//!   [`privileged`]); nothing else runs as root.

mod app;
mod appearance;
mod autostart;
mod desktop_session;
mod firmware;
mod first_run;
mod gsettings;
mod keyboard;
mod power;
mod privileged;
mod top_bar;
mod touchpad;
mod ui;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [] => app::run_settings(),
        [command] if command == "first-run" => app::run_first_run(),
        #[cfg(target_os = "linux")]
        [command] if command == "power-upower" => {
            power::critical::prepare().map_err(|error| error.to_string())
        }
        #[cfg(target_os = "linux")]
        [command] if command == "power-monitor" => {
            power::automatic::monitor().map_err(|error| error.to_string())
        }
        [area, command] if area == "keyboard" && command == "status" => print_status(),
        [area, command] if area == "autostart" && command == "update" => {
            autostart::update(Path::new(autostart::SOURCE), Path::new(autostart::DIR))
                .map_err(|error| format!("{}: {error}", autostart::DIR))
        }
        [area, command] if area == "power" && command == "status" => {
            print!("{}", power::status_report());
            Ok(())
        }
        #[cfg(target_os = "linux")]
        [area, command] if area == "power" && command == "watch" => {
            power::watch::run();
            Ok(())
        }
        [area, command, mode] if area == "power" && command == "choose" => {
            power::choose_named(mode).map_err(|error| error.to_string())
        }
        [area, command, options @ ..] if area == "power" && command == "measure" => {
            power::measure::Options::parse(options)
                .and_then(|options| power::measure::run(&options))
                .map(|report| print!("{report}"))
                .map_err(|error| error.to_string())
        }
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
