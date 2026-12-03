//! Connects the settings window to the system. Rust reads and changes the
//! settings; the window only shows them and reports what the user picked.

use std::path::Path;
use std::thread;

use slint::ComponentHandle;

use crate::keyboard::{ChromebookKeyboard, KeyboardChange, SearchKeyMode, TopRowMode};
use crate::privileged;
use crate::top_bar;
use crate::ui::{AppWindow, ApplyState, KeyboardState};

/// The app ID: the desktop file's name, so GNOME matches the window to it.
const APP_ID: &str = "org.tillyos.Settings";

pub(crate) fn run() -> Result<(), slint::PlatformError> {
    // Creating the window starts the platform, which set_xdg_app_id needs;
    // the ID still takes effect because the window is not shown yet.
    let window = AppWindow::new()?;
    slint::set_xdg_app_id(APP_ID)?;
    // No Chromebook keyboard, or sysfs we cannot read: the page says the
    // settings are unavailable.
    let keyboard = ChromebookKeyboard::discover(Path::new("/sys"))
        .inspect_err(|error| eprintln!("tillyos-settings: {error}"))
        .ok()
        .flatten();
    if let Some(keyboard) = keyboard {
        connect_keyboard(&window, keyboard);
        connect_top_bar(&window);
    }
    window.run()
}

fn connect_keyboard(window: &AppWindow, keyboard: ChromebookKeyboard) {
    let state = window.global::<KeyboardState>();
    state.set_available(true);
    state.set_search_key_available(keyboard.has_search_key());
    state.set_function_key_count(i32::try_from(keyboard.top_row_len()).unwrap_or(i32::MAX));
    show_current_settings(window, &keyboard, ApplyState::Idle, String::new());

    let (weak, board) = (window.as_weak(), keyboard.clone());
    state.on_top_row_requested(move |function_keys| {
        let mode = if function_keys {
            TopRowMode::Function
        } else {
            TopRowMode::Media
        };
        request(&weak, &board, KeyboardChange::TopRow(mode));
    });
    let weak = window.as_weak();
    state.on_search_key_requested(move |caps_lock| {
        let mode = if caps_lock {
            SearchKeyMode::CapsLock
        } else {
            SearchKeyMode::Search
        };
        request(&weak, &keyboard, KeyboardChange::SearchKey(mode));
    });
}

/// Show that a change is under way, then make it off the UI thread.
fn request(weak: &slint::Weak<AppWindow>, keyboard: &ChromebookKeyboard, change: KeyboardChange) {
    if let Some(window) = weak.upgrade() {
        window
            .global::<KeyboardState>()
            .set_apply_state(ApplyState::Applying);
    }
    let (weak, keyboard) = (weak.clone(), keyboard.clone());
    thread::spawn(move || {
        let (outcome, detail) = match privileged::request(change) {
            Ok(()) => (ApplyState::Done, String::new()),
            Err(error) => (ApplyState::Failed, error.to_string()),
        };
        // If the window has closed there is nothing left to update.
        let _closed = weak.upgrade_in_event_loop(move |window| {
            show_current_settings(&window, &keyboard, outcome, detail);
        });
    });
}

/// Show the settings udev actually applied, which differ from the request if
/// the change failed or was cancelled.
fn show_current_settings(
    window: &AppWindow,
    keyboard: &ChromebookKeyboard,
    outcome: ApplyState,
    detail: String,
) {
    let state = window.global::<KeyboardState>();
    match keyboard.current_settings() {
        Ok(settings) => {
            state.set_function_keys(settings.top_row == TopRowMode::Function);
            state.set_search_is_caps_lock(settings.search_key == SearchKeyMode::CapsLock);
            state.set_apply_state(outcome);
            state.set_error_detail(detail.into());
        }
        Err(error) => {
            state.set_apply_state(ApplyState::Failed);
            state.set_error_detail(error.to_string().into());
        }
    }
}

/// The "Keyboard Menu" switch: the GNOME top-bar extension, per user. No
/// root needed; the change runs off the UI thread like the others.
fn connect_top_bar(window: &AppWindow) {
    if !top_bar::is_available() {
        return;
    }
    let state = window.global::<KeyboardState>();
    state.set_top_bar_available(true);
    show_top_bar(window, ApplyState::Idle, String::new());
    let weak = window.as_weak();
    state.on_top_bar_requested(move |on| {
        if let Some(window) = weak.upgrade() {
            window
                .global::<KeyboardState>()
                .set_apply_state(ApplyState::Applying);
        }
        let weak = weak.clone();
        thread::spawn(move || {
            let (outcome, detail) = match top_bar::set_enabled(on) {
                Ok(()) => (ApplyState::Done, String::new()),
                Err(error) => (ApplyState::Failed, error.to_string()),
            };
            // If the window has closed there is nothing left to update.
            let _closed = weak.upgrade_in_event_loop(move |window| {
                show_top_bar(&window, outcome, detail);
            });
        });
    });
}

/// Show whether the extension is on now, which differs from the request if
/// the change failed.
fn show_top_bar(window: &AppWindow, outcome: ApplyState, detail: String) {
    let state = window.global::<KeyboardState>();
    match top_bar::is_enabled() {
        Ok(on) => {
            state.set_top_bar_enabled(on);
            state.set_apply_state(outcome);
            state.set_error_detail(detail.into());
        }
        Err(error) => {
            state.set_apply_state(ApplyState::Failed);
            state.set_error_detail(error.to_string().into());
        }
    }
}
