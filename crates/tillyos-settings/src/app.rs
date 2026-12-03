//! Connects the window to the system. Rust reads and changes the settings;
//! the window only shows them and reports what the user picked.
//!
//! The same window, with the same pages, serves two modes: TillyOS Settings,
//! and the first-run wizard that steps through the pages once per user.

use std::path::Path;
use std::thread;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::appearance;
use crate::first_run;
use crate::keyboard::{ChromebookKeyboard, KeyboardChange, SearchKeyMode, TopRowMode};
use crate::privileged;
use crate::top_bar;
use crate::ui::{AppWindow, AppearanceState, ApplyState, KeyboardState, Navigation, SettingsPage};

/// The app ID: the desktop file's name, so GNOME matches the window to it.
const APP_ID: &str = "org.tillyos.Settings";

/// Every settings page, in sidebar and wizard order. A page added to the
/// `SettingsPage` enum (ui/state.slint) goes here too, and `is_available`
/// will not compile until it says when the page applies.
const ALL_PAGES: [SettingsPage; 2] = [SettingsPage::Appearance, SettingsPage::Keyboard];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Settings,
    FirstRun,
}

/// The settings window.
pub(crate) fn run_settings() -> Result<(), String> {
    open(Mode::Settings)?
        .run()
        .map_err(|error| error.to_string())
}

/// The first-run wizard, unless this user has already seen it. Finishing
/// it or closing the window both count as seen: every choice has already
/// been applied, and TillyOS Settings can change it later.
pub(crate) fn run_first_run() -> Result<(), String> {
    let stamp = first_run::user_stamp().map_err(|error| error.to_string())?;
    if first_run::is_done(&stamp) {
        return Ok(());
    }
    let window = open(Mode::FirstRun)?;
    window.global::<Navigation>().on_first_run_finished(|| {
        // Nothing to do if the event loop has already stopped.
        let _stopped = slint::quit_event_loop();
    });
    window.run().map_err(|error| error.to_string())?;
    first_run::mark_done(&stamp).map_err(|error| error.to_string())
}

/// Create the window and connect every page that this computer supports.
fn open(mode: Mode) -> Result<AppWindow, String> {
    // Creating the window starts the platform, which set_xdg_app_id needs;
    // the ID still takes effect because the window is not shown yet.
    let window = AppWindow::new().map_err(|error| error.to_string())?;
    slint::set_xdg_app_id(APP_ID).map_err(|error| error.to_string())?;

    // No Chromebook keyboard, or sysfs we cannot read: the page says the
    // settings are unavailable.
    let keyboard = ChromebookKeyboard::discover(Path::new("/sys"))
        .inspect_err(|error| eprintln!("tillyos-settings: {error}"))
        .ok()
        .flatten();
    let available = Available {
        appearance: appearance::is_available(),
        keyboard: keyboard.is_some(),
    };
    if available.appearance {
        connect_appearance(&window);
    }
    if let Some(keyboard) = keyboard {
        connect_keyboard(&window, keyboard);
        connect_top_bar(&window);
    }

    let navigation = window.global::<Navigation>();
    navigation.set_first_run(mode == Mode::FirstRun);
    navigation.set_pages(ModelRc::new(VecModel::from(pages(mode, available))));
    Ok(window)
}

/// What this computer supports.
#[derive(Debug, Clone, Copy)]
struct Available {
    appearance: bool,
    keyboard: bool,
}

/// The pages to show: all of them in the settings window, where an
/// unavailable page says why; only the usable ones in the wizard, which
/// should not ask about hardware the computer does not have.
fn pages(mode: Mode, available: Available) -> Vec<SettingsPage> {
    ALL_PAGES
        .into_iter()
        .filter(|&page| mode == Mode::Settings || is_available(page, available))
        .collect()
}

fn is_available(page: SettingsPage, available: Available) -> bool {
    match page {
        SettingsPage::Appearance => available.appearance,
        SettingsPage::Keyboard => available.keyboard,
    }
}

/// Make a change off the UI thread, then show the result with `show`,
/// which reads the setting back so the window shows what actually applied.
fn apply_in_background(
    weak: &slint::Weak<AppWindow>,
    work: impl FnOnce() -> tillyos::Result<()> + Send + 'static,
    show: impl FnOnce(&AppWindow, ApplyState, String) + Send + 'static,
) {
    let weak = weak.clone();
    thread::spawn(move || {
        let (outcome, detail) = match work() {
            Ok(()) => (ApplyState::Done, String::new()),
            Err(error) => (ApplyState::Failed, error.to_string()),
        };
        // If the window has closed there is nothing left to update.
        let _closed = weak.upgrade_in_event_loop(move |window| show(&window, outcome, detail));
    });
}

/// Light or dark style: GNOME's setting, per user, so no root.
fn connect_appearance(window: &AppWindow) {
    let state = window.global::<AppearanceState>();
    state.set_available(true);
    show_appearance(window, ApplyState::Idle, String::new());
    let weak = window.as_weak();
    state.on_dark_requested(move |dark| {
        if let Some(window) = weak.upgrade() {
            window
                .global::<AppearanceState>()
                .set_apply_state(ApplyState::Applying);
        }
        apply_in_background(&weak, move || appearance::set_dark(dark), show_appearance);
    });
}

/// Show the style the desktop has now, which differs from the request if
/// the change failed.
fn show_appearance(window: &AppWindow, outcome: ApplyState, detail: String) {
    let state = window.global::<AppearanceState>();
    match appearance::is_dark() {
        Ok(dark) => {
            state.set_dark(dark);
            state.set_apply_state(outcome);
            state.set_error_detail(detail.into());
        }
        Err(error) => {
            state.set_apply_state(ApplyState::Failed);
            state.set_error_detail(error.to_string().into());
        }
    }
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
    let keyboard = keyboard.clone();
    apply_in_background(
        weak,
        move || privileged::request(change),
        move |window, outcome, detail| show_current_settings(window, &keyboard, outcome, detail),
    );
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
        apply_in_background(&weak, move || top_bar::set_enabled(on), show_top_bar);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_lists_every_page() {
        let none = Available {
            appearance: false,
            keyboard: false,
        };
        assert_eq!(pages(Mode::Settings, none), ALL_PAGES.to_vec());
    }

    #[test]
    fn first_run_skips_what_this_computer_cannot_use() {
        let no_keyboard = Available {
            appearance: true,
            keyboard: false,
        };
        assert_eq!(
            pages(Mode::FirstRun, no_keyboard),
            vec![SettingsPage::Appearance]
        );
        let both = Available {
            appearance: true,
            keyboard: true,
        };
        assert_eq!(pages(Mode::FirstRun, both), ALL_PAGES.to_vec());
    }
}
