//! Connects the settings window to the system. Rust reads and changes the
//! settings; the window only shows them and reports what the user picked.

use std::path::Path;
use std::thread;

use slint::ComponentHandle;

use crate::privileged;
use crate::top_row::{TopRowKeyboard, TopRowMode};
use crate::ui::{AppWindow, ApplyState, KeyboardState};

pub(crate) fn run() -> Result<(), slint::PlatformError> {
    let window = AppWindow::new()?;
    // No top row, or sysfs we cannot read: the page says the setting is unavailable.
    let keyboard = TopRowKeyboard::discover(Path::new("/sys"))
        .inspect_err(|error| eprintln!("tillyos-settings: {error}"))
        .ok()
        .flatten();
    let state = window.global::<KeyboardState>();
    if let Some(keyboard) = keyboard {
        state.set_top_row_available(true);
        state.set_function_key_count(i32::try_from(keyboard.key_count()).unwrap_or(i32::MAX));
        show_current_mode(&window, &keyboard, ApplyState::Idle, String::new());
        let weak = window.as_weak();
        state.on_top_row_requested(move |function_keys| {
            let mode = if function_keys {
                TopRowMode::Function
            } else {
                TopRowMode::Media
            };
            if let Some(window) = weak.upgrade() {
                window
                    .global::<KeyboardState>()
                    .set_top_row_state(ApplyState::Applying);
            }
            apply_in_background(weak.clone(), keyboard.clone(), mode);
        });
    }
    window.run()
}

/// Run the privileged change off the UI thread, then show the outcome.
fn apply_in_background(weak: slint::Weak<AppWindow>, keyboard: TopRowKeyboard, mode: TopRowMode) {
    thread::spawn(move || {
        let (outcome, detail) = match privileged::request_top_row(mode) {
            Ok(()) => (ApplyState::Done, String::new()),
            Err(error) => (ApplyState::Failed, error.to_string()),
        };
        // If the window has closed there is nothing left to update.
        let _closed = weak.upgrade_in_event_loop(move |window| {
            show_current_mode(&window, &keyboard, outcome, detail);
        });
    });
}

/// Show the mode udev actually applied, which may differ from the request
/// if the change failed or was cancelled.
fn show_current_mode(
    window: &AppWindow,
    keyboard: &TopRowKeyboard,
    outcome: ApplyState,
    detail: String,
) {
    let state = window.global::<KeyboardState>();
    match keyboard.current_mode() {
        Ok(mode) => {
            state.set_function_keys(mode == TopRowMode::Function);
            state.set_top_row_state(outcome);
            state.set_error_detail(detail.into());
        }
        Err(error) => {
            state.set_top_row_state(ApplyState::Failed);
            state.set_error_detail(error.to_string().into());
        }
    }
}
