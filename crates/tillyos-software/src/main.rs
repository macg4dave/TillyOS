//! TillyOS Software Centre: choose application groups by subject from the
//! TillyOS catalogue and install them.
//!
//! - No arguments: the window, as the user (see [`app`]).
//! - `install [--report] GROUP...`: install catalogue groups as root (see
//!   [`install`]); the window runs it through pkexec with `--report`.
//!
//! Exit status for `install`: 0 when every group is complete, 1 when one is
//! incomplete, 2 when the request was refused.

mod app;
#[cfg(target_os = "linux")]
mod appearance;
mod browse;
mod install;
mod mimeapps;
mod progress;
mod protocol;
mod system;
mod ui;

use std::process::ExitCode;

use tillyos::apps::{self, CATALOGUE, Catalogue};

const USAGE: &str = "Usage: tillyos-software [install [--report] GROUP...]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        None => match app::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("tillyos-software: {error}");
                ExitCode::FAILURE
            }
        },
        Some((command, rest)) if command == "install" => {
            let (report, groups) = match rest.split_first() {
                Some((flag, groups)) if flag == "--report" => (true, groups),
                _ => (false, rest),
            };
            install(report, groups)
        }
        Some(_) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(target_os = "linux")]
fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

// The installer is for Debian; elsewhere it refuses.
#[cfg(not(target_os = "linux"))]
fn is_root() -> bool {
    false
}

fn install(report: bool, groups: &[String]) -> ExitCode {
    let share = apps::share_dir();
    let catalogue = match Catalogue::load(&share.join(CATALOGUE)) {
        Ok(catalogue) => catalogue,
        Err(error) => {
            eprintln!("tillyos-software: {error}");
            return ExitCode::from(2);
        }
    };
    let request = install::Request {
        groups,
        refresh: report,
        root: is_root(),
    };
    let mut host = system::Host::new(report);
    match install::install(&mut host, &catalogue, &share, &request) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(refused) => {
            eprintln!("tillyos-software: {refused}");
            ExitCode::from(2)
        }
    }
}
