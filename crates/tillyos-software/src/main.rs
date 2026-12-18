//! TillyOS Software Centre: find the applications TillyOS recommends,
//! install them and remove them again.
//!
//! - No arguments: the window, as the user (see [`app`]).
//! - `install|remove [--report] APP...`: install or remove catalogue apps as
//!   root (see [`install`]); the window runs it through pkexec with
//!   `--report`.
//!
//! Exit status for `install` and `remove`: 0 when every app is complete, 1
//! when one is not, 2 when the request was refused.

mod app;
#[cfg(target_os = "linux")]
mod appearance;
mod browse;
mod icons;
mod install;
mod mimeapps;
mod problem;
mod progress;
mod protocol;
mod system;
mod ui;
#[cfg(test)]
mod ui_tests;

use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use tillyos::apps::{self, App, CATALOGUE, Catalogue};

use crate::install::Action;

/// Package lists younger than this are not refreshed before installing.
const LISTS_MAX_AGE: Duration = Duration::from_secs(60 * 60);

const USAGE: &str = "Usage: tillyos-software [install|remove [--report] APP...]";

/// As in Catalogue::all_packages, include each directly referenced app.
/// Keep the app objects so desktop variants can be resolved individually.
fn components<'a>(catalogue: &'a Catalogue, app: &'a App) -> impl Iterator<Item = &'a App> {
    std::iter::once(app).chain(app.includes.iter().filter_map(|id| catalogue.app(id)))
}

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
        Some((command, rest)) if command == "install" || command == "remove" => {
            let action = if command == "install" {
                Action::Install
            } else {
                Action::Remove
            };
            let (report, ids) = match rest.split_first() {
                Some((flag, ids)) if flag == "--report" => (true, ids),
                _ => (false, rest),
            };
            act(action, report, ids)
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

// Installing is for Debian; elsewhere it refuses.
#[cfg(not(target_os = "linux"))]
fn is_root() -> bool {
    false
}

fn act(action: Action, report: bool, ids: &[String]) -> ExitCode {
    let share = apps::share_dir();
    let catalogue = match Catalogue::load(&share.join(CATALOGUE)) {
        Ok(catalogue) => catalogue,
        Err(error) => {
            eprintln!("tillyos-software: {error}");
            return ExitCode::from(2);
        }
    };
    let request = install::Request {
        action,
        apps: ids,
        // The window's installs refresh old lists first; the installer's
        // finish hook has just refreshed them.
        refresh: report && !system::lists_are_fresh(Path::new("/var/lib/apt/lists"), LISTS_MAX_AGE),
        root: is_root(),
    };
    let mut host = system::Host::new(report);
    match install::run(&mut host, &catalogue, &share, &request) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(refused) => {
            eprintln!("tillyos-software: {refused}");
            ExitCode::from(2)
        }
    }
}
