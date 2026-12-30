//! Connects the window to the system. Rust reads and changes the settings;
//! the window only shows them and reports what the user picked.
//!
//! The same window, with the same pages, serves two modes: TillyOS Settings,
//! and the first-run wizard that steps through the pages once per desktop.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::appearance;
use crate::firmware::{self, FirmwareChange, FirmwareSettings};
use crate::first_run;
use crate::keyboard::{ChromebookKeyboard, KeyboardChange, SearchKeyMode, TopRowMode};
use crate::power::{self, Profile};
use crate::privileged::{self, Change};
use crate::top_bar::{self, PowerPart};
use crate::touchpad::{self, ThreeFingerTap};
use crate::ui::{
    AppWindow, AppearanceState, ApplyState, FirmwareState, KeyboardState, Navigation, PowerProfile,
    PowerState, SettingsPage, TouchpadState,
};

/// The app ID: the desktop file's name, so GNOME matches the window to it.
const APP_ID: &str = "org.tillyos.Settings";

/// Every settings page, in sidebar and wizard order. A page added to the
/// `SettingsPage` enum (ui/state.slint) goes here too, and `is_available`,
/// `in_settings` and `in_first_run` will not compile until they say when it
/// applies.
const ALL_PAGES: [SettingsPage; 5] = [
    SettingsPage::Appearance,
    SettingsPage::Keyboard,
    SettingsPage::Touchpad,
    SettingsPage::Power,
    SettingsPage::Advanced,
];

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

/// The first-run wizard, unless this user has already seen it on this desktop. Finishing
/// it or closing the window both count as seen: every choice has already
/// been applied, and TillyOS Settings can change it later.
pub(crate) fn run_first_run() -> Result<(), String> {
    let stamp = first_run::user_stamp().map_err(|error| error.to_string())?;
    if first_run::is_done(&stamp) {
        return Ok(());
    }
    run_wizard(&stamp)?;
    #[cfg(target_os = "linux")]
    if first_run::claim_software(&stamp) {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new("/usr/bin/tillyos-software").exec();
        eprintln!("tillyos-software: {error}");
    }
    Ok(())
}

fn run_wizard(stamp: &std::path::Path) -> Result<(), String> {
    let window = open(Mode::FirstRun)?;
    // Nothing on this computer to ask about: do not show an empty wizard.
    if window.global::<Navigation>().get_pages().row_count() == 0 {
        return first_run::mark_done(stamp).map_err(|error| error.to_string());
    }
    window.global::<Navigation>().on_first_run_finished(|| {
        // Nothing to do if the event loop has already stopped.
        let _stopped = slint::quit_event_loop();
    });
    window.run().map_err(|error| error.to_string())?;
    first_run::mark_done(stamp).map_err(|error| error.to_string())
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
        appearance: includes(mode, SettingsPage::Appearance) && appearance::is_available(),
        keyboard: keyboard.is_some(),
        firmware: includes(mode, SettingsPage::Advanced) && firmware::is_available(),
    };
    if available.appearance {
        connect_appearance(&window);
    }
    if available.firmware {
        connect_firmware(&window);
    }
    if includes(mode, SettingsPage::Power) {
        connect_power(&window);
    }
    if includes(mode, SettingsPage::Touchpad) && top_bar::is_gnome_session() {
        connect_touchpad(&window);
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
    firmware: bool,
}

/// The pages to show. The settings window lists its pages even when
/// unavailable, and the page says why. The wizard shows only first-run
/// pages this computer can use, so it never asks about hardware it does not
/// have.
fn pages(mode: Mode, available: Available) -> Vec<SettingsPage> {
    ALL_PAGES
        .into_iter()
        .filter(|&page| {
            includes(mode, page) && (mode == Mode::Settings || is_available(page, available))
        })
        .collect()
}

fn includes(mode: Mode, page: SettingsPage) -> bool {
    match mode {
        Mode::Settings => in_settings(page),
        Mode::FirstRun => in_first_run(page),
    }
}

fn is_available(page: SettingsPage, available: Available) -> bool {
    match page {
        SettingsPage::Appearance => available.appearance,
        SettingsPage::Keyboard => available.keyboard,
        SettingsPage::Touchpad => false, // Never in the wizard.
        SettingsPage::Power => false,    // Discovered on page open, outside the wizard.
        SettingsPage::Advanced => available.firmware,
    }
}

/// Whether the settings window lists the page. Appearance is first-run only:
/// GNOME Settings already has the light and dark style.
fn in_settings(page: SettingsPage) -> bool {
    match page {
        SettingsPage::Appearance => false,
        SettingsPage::Keyboard
        | SettingsPage::Touchpad
        | SettingsPage::Power
        | SettingsPage::Advanced => true,
    }
}

/// Whether the first-run wizard offers the page. Touchpad, power modes and
/// advanced settings are for people who go looking for them.
fn in_first_run(page: SettingsPage) -> bool {
    match page {
        SettingsPage::Appearance | SettingsPage::Keyboard => true,
        SettingsPage::Touchpad | SettingsPage::Power | SettingsPage::Advanced => false,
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

// Both desktop backends can spawn several commands. Do the readback on
// the same worker as the write, even if the desktop rejected the change.
fn desktop_value<C, T>(
    requested: Option<C>,
    write: impl FnOnce(C) -> tillyos::Result<()>,
    read: impl FnOnce() -> tillyos::Result<T>,
) -> (Option<T>, ApplyState, String) {
    let change = requested.map(write);
    match (read(), change) {
        (Err(error), _) => (None, ApplyState::Failed, error.to_string()),
        (Ok(value), Some(Err(error))) => (Some(value), ApplyState::Failed, error.to_string()),
        (Ok(value), Some(Ok(()))) => (Some(value), ApplyState::Done, String::new()),
        (Ok(value), None) => (Some(value), ApplyState::Idle, String::new()),
    }
}

fn appearance_in_background(window: &AppWindow, requested: Option<bool>) {
    let weak = window.as_weak();
    thread::spawn(move || {
        let (value, outcome, detail) =
            desktop_value(requested, appearance::set_dark, appearance::is_dark);
        let _closed = weak.upgrade_in_event_loop(move |window| {
            let state = window.global::<AppearanceState>();
            if let Some(dark) = value {
                state.set_dark(dark);
            }
            state.set_loaded(true);
            state.set_apply_state(outcome);
            state.set_error_detail(detail.into());
        });
    });
}

fn connect_appearance(window: &AppWindow) {
    let state = window.global::<AppearanceState>();
    state.set_available(true);
    appearance_in_background(window, None);
    let weak = window.as_weak();
    state.on_dark_requested(move |dark| {
        if let Some(window) = weak.upgrade() {
            let state = window.global::<AppearanceState>();
            if state.get_loaded() && state.get_apply_state() != ApplyState::Applying {
                state.set_apply_state(ApplyState::Applying);
                appearance_in_background(&window, Some(dark));
            }
        }
    });
}

/// The firmware's startup settings. Reading and changing them both run the
/// root helper, so both happen off the UI thread; after a change the
/// settings are read again, so the page shows what the firmware kept.
fn connect_firmware(window: &AppWindow) {
    let state = window.global::<FirmwareState>();
    state.set_available(true);

    let weak = window.as_weak();
    state.on_load_requested(move || firmware_in_background(&weak, None));
    let weak = window.as_weak();
    state.on_external_boot_requested(move |on| {
        firmware_in_background(&weak, Some(FirmwareChange::ExternalBoot(on)));
    });
    let weak = window.as_weak();
    state.on_default_external_requested(move |external| {
        firmware_in_background(&weak, Some(FirmwareChange::DefaultExternal(external)));
    });
}

/// Make `change` (if any), then read the settings, off the UI thread.
fn firmware_in_background(weak: &slint::Weak<AppWindow>, change: Option<FirmwareChange>) {
    let Some(window) = weak.upgrade() else {
        return;
    };
    let state = window.global::<FirmwareState>();
    if state.get_apply_state() == ApplyState::Applying {
        return;
    }
    state.set_apply_state(ApplyState::Applying);
    let weak = weak.clone();
    thread::spawn(move || {
        let applied = change.map(|change| privileged::request(Change::Firmware(change)));
        let settings = privileged::firmware_status();
        let _closed = weak.upgrade_in_event_loop(move |window| {
            show_firmware(&window, applied, settings);
        });
    });
}

fn show_firmware(
    window: &AppWindow,
    applied: Option<tillyos::Result<()>>,
    settings: tillyos::Result<FirmwareSettings>,
) {
    let state = window.global::<FirmwareState>();
    match settings {
        Ok(settings) => {
            state.set_external_boot(settings.external_boot);
            state.set_default_external(settings.default_external);
            state.set_loaded(true);
            match applied {
                Some(Err(error)) => {
                    state.set_apply_state(ApplyState::Failed);
                    state.set_error_detail(error.to_string().into());
                }
                Some(Ok(())) => {
                    state.set_apply_state(ApplyState::Done);
                    state.set_error_detail("".into());
                }
                None => {
                    state.set_apply_state(ApplyState::Idle);
                    state.set_error_detail("".into());
                }
            }
        }
        Err(error) => {
            state.set_loaded(false);
            state.set_apply_state(ApplyState::Failed);
            let detail = match applied {
                Some(Err(change)) => format!("{change}\n{error}"),
                _ => error.to_string(),
            };
            state.set_error_detail(detail.into());
        }
    }
}

/// Power profiles. The root helper applies the profile; then, as the user,
/// the profile's per-user changes (a one-off dimming, animations).
fn connect_power(window: &AppWindow) {
    let state = window.global::<PowerState>();
    let weak = window.as_weak();
    state.on_opened(move || {
        if let Some(window) = weak.upgrade() {
            let state = window.global::<PowerState>();
            state.set_available(power::is_available());
            if state.get_available() && state.get_apply_state() != ApplyState::Applying {
                refresh_power(&window);
            }
        }
    });
    let weak = window.as_weak();
    state.on_refresh(move || {
        if let Some(window) = weak.upgrade() {
            refresh_power(&window);
        }
    });
    let weak = window.as_weak();
    state.on_default_requested(move |key, requested| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let state = window.global::<PowerState>();
        if state.get_apply_state() == ApplyState::Applying {
            return;
        }
        let change = if key == "reset" {
            Change::ResetDefaults
        } else {
            let Some(profile) = profile_from_ui(requested) else {
                return;
            };
            Change::PowerDefault(key.to_string(), profile)
        };
        state.set_apply_state(ApplyState::Applying);
        apply_in_background(&weak, move || privileged::request(change), show_power);
    });
    connect_battery(window);
    let weak = window.as_weak();
    state.on_profile_requested(move |requested| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let state = window.global::<PowerState>();
        if state.get_apply_state() == ApplyState::Applying {
            return;
        }
        state.set_apply_state(ApplyState::Applying);
        let profile = profile_from_ui(requested);
        apply_in_background(&weak, move || power::choose(profile), show_power);
    });
    connect_power_indicator(window);
}

/// The "Top Bar" switches: the GNOME power indicator and what it shows, per
/// user. The top bar follows each change at once.
fn connect_power_indicator(window: &AppWindow) {
    if !top_bar::POWER.is_available() {
        return;
    }
    let state = window.global::<PowerState>();
    state.set_top_bar_available(true);
    power_indicator_in_background(window, None);
    let request = |part| {
        let weak = window.as_weak();
        move |on| {
            if let Some(window) = weak.upgrade()
                && window.global::<PowerState>().get_top_bar_state() != ApplyState::Applying
            {
                power_indicator_in_background(&window, Some((part, on)));
            }
        }
    };
    state.on_top_bar_requested(request(PowerPart::Indicator));
    state.on_top_bar_icon_requested(request(PowerPart::Icon));
    state.on_top_bar_time_requested(request(PowerPart::Time));
}

fn power_indicator_in_background(window: &AppWindow, requested: Option<(PowerPart, bool)>) {
    // The switches wait for the first reading too.
    window
        .global::<PowerState>()
        .set_top_bar_state(ApplyState::Applying);
    let weak = window.as_weak();
    thread::spawn(move || {
        let (value, outcome, detail) = desktop_value(
            requested,
            |(part, on)| part.set_shown(on),
            || {
                Ok((
                    PowerPart::Indicator.is_shown()?,
                    PowerPart::Icon.is_shown()?,
                    PowerPart::Time.is_shown()?,
                ))
            },
        );
        let _closed = weak.upgrade_in_event_loop(move |window| {
            let state = window.global::<PowerState>();
            if let Some((indicator, icon, time)) = value {
                state.set_top_bar_enabled(indicator);
                state.set_top_bar_icon(icon);
                state.set_top_bar_time(time);
            }
            state.set_top_bar_state(outcome);
            state.set_top_bar_error(detail.into());
        });
    });
}
/// The battery's health and power use, and UPower's charge limit. Readings
/// wait on the embedded controller and the system bus, so they run off the
/// UI thread, one periodic reading at a time.
fn connect_battery(window: &AppWindow) {
    let state = window.global::<PowerState>();
    let reading = Arc::new(AtomicBool::new(false));
    let weak = window.as_weak();
    state.on_battery_refresh(move || {
        let Some(window) = weak.upgrade() else {
            return;
        };
        if window.global::<PowerState>().get_charge_limit_state() == ApplyState::Applying
            || reading.swap(true, Ordering::AcqRel)
        {
            return;
        }
        battery_in_background(&weak, None, Some(Arc::clone(&reading)));
    });
    let weak = window.as_weak();
    state.on_charge_limit_requested(move |enabled| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let state = window.global::<PowerState>();
        if state.get_charge_limit_state() == ApplyState::Applying {
            return;
        }
        state.set_charge_limit_state(ApplyState::Applying);
        battery_in_background(&weak, Some(enabled), None);
    });
}

/// Make the change (if any), then read the battery and the limit back.
fn battery_in_background(
    weak: &slint::Weak<AppWindow>,
    change: Option<bool>,
    reading: Option<Arc<AtomicBool>>,
) {
    let weak = weak.clone();
    thread::spawn(move || {
        let applied = change.map(power::battery::set_charge_limit);
        let summary = power::battery::Summary::read(Path::new("/"));
        let limit = power::battery::charge_limit();
        if let Some(reading) = reading {
            reading.store(false, Ordering::Release);
        }
        let _closed = weak.upgrade_in_event_loop(move |window| {
            show_battery(&window, summary, limit, applied);
        });
    });
}

fn show_battery(
    window: &AppWindow,
    summary: Option<power::battery::Summary>,
    limit: tillyos::Result<Option<power::battery::ChargeLimit>>,
    applied: Option<tillyos::Result<()>>,
) {
    let state = window.global::<PowerState>();
    state.set_battery_present(summary.is_some());
    if let Some(summary) = summary {
        state.set_battery_use(summary.use_text().into());
        state.set_battery_health(summary.health_text().into());
    }
    // A periodic reading must not undo a change that is still being made.
    let changing = applied.is_none() && state.get_charge_limit_state() == ApplyState::Applying;
    match limit {
        Ok(Some(limit)) => {
            state.set_charge_limit_available(true);
            state.set_charge_limit_end(i32::try_from(limit.end).unwrap_or(100));
            if !changing {
                state.set_charge_limit_enabled(limit.enabled);
            }
        }
        Ok(None) => state.set_charge_limit_available(false),
        // Keep showing the last state; say why if a change failed.
        Err(error) => eprintln!("tillyos-settings: charge limit: {error}"),
    }
    match applied {
        Some(Ok(())) => {
            state.set_charge_limit_state(ApplyState::Done);
            state.set_charge_limit_error("".into());
        }
        Some(Err(error)) => {
            state.set_charge_limit_state(ApplyState::Failed);
            state.set_charge_limit_error(error.to_string().into());
        }
        None => {}
    }
}

/// Show the saved profile, which differs from the request if the change
/// failed, and anything the last change could not do.
fn show_power(window: &AppWindow, outcome: ApplyState, detail: String) {
    refresh_power(window);
    let state = window.global::<PowerState>();
    state.set_apply_state(outcome);
    state.set_error_detail(detail.into());
}

fn refresh_power(window: &AppWindow) {
    let state = window.global::<PowerState>();
    let power::Current {
        profile,
        automatic,
        last,
    } = power::current();
    let defaults = power::Defaults::current();
    state.set_charging(profile_to_ui(defaults.charging));
    state.set_battery(profile_to_ui(defaults.battery));
    state.set_quiet(profile_to_ui(defaults.quiet));
    state.set_playback(profile_to_ui(defaults.playback));
    state.set_busy(profile_to_ui(defaults.busy));
    state.set_active_profile(profile_to_ui(profile));
    state.set_profile(if automatic {
        PowerProfile::Automatic
    } else {
        profile_to_ui(profile)
    });
    let partial = last
        .map(|last| last.error.unwrap_or_else(|| last.failed.join("\n")))
        .unwrap_or_default();
    state.set_partial_detail(partial.into());
}

fn profile_from_ui(profile: PowerProfile) -> Option<Profile> {
    Some(match profile {
        PowerProfile::Automatic => return None,
        PowerProfile::Normal => Profile::Normal,
        PowerProfile::Balanced => Profile::Balanced,
        PowerProfile::Extreme => Profile::Extreme,
    })
}

fn profile_to_ui(profile: Profile) -> PowerProfile {
    match profile {
        Profile::Normal => PowerProfile::Normal,
        Profile::Balanced => PowerProfile::Balanced,
        Profile::Extreme => PowerProfile::Extreme,
    }
}

fn connect_keyboard(window: &AppWindow, keyboard: ChromebookKeyboard) {
    let state = window.global::<KeyboardState>();
    state.set_available(true);
    state.set_search_key_available(keyboard.has_search_key());
    state.set_function_key_count(i32::try_from(keyboard.top_row_len()).unwrap_or(i32::MAX));
    let keyboard = Arc::new(keyboard);
    keyboard_in_background(window, Arc::clone(&keyboard), None);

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

fn request(
    weak: &slint::Weak<AppWindow>,
    keyboard: &Arc<ChromebookKeyboard>,
    change: KeyboardChange,
) {
    let Some(window) = weak.upgrade() else {
        return;
    };
    let state = window.global::<KeyboardState>();
    if state.get_loaded() && state.get_apply_state() != ApplyState::Applying {
        state.set_apply_state(ApplyState::Applying);
        keyboard_in_background(&window, Arc::clone(keyboard), Some(change));
    }
}

/// udevadm can wait on the device database during login or reattachment.
/// Keep both the initial query and the post-change read off the UI thread.
fn keyboard_in_background(
    window: &AppWindow,
    keyboard: Arc<ChromebookKeyboard>,
    change: Option<KeyboardChange>,
) {
    let weak = window.as_weak();
    thread::spawn(move || {
        let initial = change.is_none();
        let (value, outcome, detail) = desktop_value(
            change,
            |change| privileged::request(Change::Keyboard(change)),
            || keyboard.current_settings(),
        );
        let _closed = weak.upgrade_in_event_loop(move |window| {
            let state = window.global::<KeyboardState>();
            if let Some(settings) = value {
                state.set_function_keys(settings.top_row == TopRowMode::Function);
                state.set_search_is_caps_lock(settings.search_key == SearchKeyMode::CapsLock);
            }
            state.set_loaded(true);
            if !initial || outcome == ApplyState::Failed {
                state.set_apply_state(outcome);
                state.set_error_detail(detail.into());
            }
        });
    });
}

/// The "Keyboard Menu" switch: the GNOME top-bar extension, per user. No
/// root needed; the change runs off the UI thread like the others.
fn connect_top_bar(window: &AppWindow) {
    if !top_bar::KEYBOARD.is_available() {
        return;
    }
    top_bar_in_background(window, None);
    let weak = window.as_weak();
    window
        .global::<KeyboardState>()
        .on_top_bar_requested(move |on| {
            if let Some(window) = weak.upgrade() {
                let state = window.global::<KeyboardState>();
                if state.get_loaded()
                    && state.get_top_bar_loaded()
                    && state.get_apply_state() != ApplyState::Applying
                {
                    state.set_apply_state(ApplyState::Applying);
                    top_bar_in_background(&window, Some(on));
                }
            }
        });
}

fn top_bar_in_background(window: &AppWindow, requested: Option<bool>) {
    window.global::<KeyboardState>().set_top_bar_available(true);
    let weak = window.as_weak();
    thread::spawn(move || {
        let (value, outcome, detail) = desktop_value(
            requested,
            |on| top_bar::KEYBOARD.set_enabled(on),
            || top_bar::KEYBOARD.is_enabled(),
        );
        let _closed = weak.upgrade_in_event_loop(move |window| {
            let state = window.global::<KeyboardState>();
            if let Some(on) = value {
                state.set_top_bar_enabled(on);
            }
            state.set_top_bar_loaded(true);
            // The initial read can finish after a keyboard change. It
            // must never unlock the controls or clear that result.
            if requested.is_some()
                || (value.is_none() && state.get_apply_state() == ApplyState::Idle)
            {
                state.set_apply_state(outcome);
                state.set_error_detail(detail.into());
            }
        });
    });
}

#[derive(Debug, Clone, Copy)]
enum TouchpadChange {
    Tap(ThreeFingerTap),
    SwipeUp(bool),
}

/// Touchpad taps and swipes: this user's GNOME settings, so no root needed.
fn connect_touchpad(window: &AppWindow) {
    let state = window.global::<TouchpadState>();
    state.set_available(true);
    state.set_swipe_available(top_bar::TOUCHPAD.is_available());
    touchpad_in_background(window, None);

    let weak = window.as_weak();
    state.on_tap_requested(move |right_click| {
        let tap = if right_click {
            ThreeFingerTap::RightClick
        } else {
            ThreeFingerTap::MiddleClick
        };
        request_touchpad(&weak, TouchpadChange::Tap(tap));
    });
    let weak = window.as_weak();
    state.on_swipe_requested(move |up| request_touchpad(&weak, TouchpadChange::SwipeUp(up)));
}

fn request_touchpad(weak: &slint::Weak<AppWindow>, change: TouchpadChange) {
    if let Some(window) = weak.upgrade()
        && window.global::<TouchpadState>().get_apply_state() != ApplyState::Applying
    {
        touchpad_in_background(&window, Some(change));
    }
}

fn touchpad_in_background(window: &AppWindow, requested: Option<TouchpadChange>) {
    // The controls wait for the first reading too.
    window
        .global::<TouchpadState>()
        .set_apply_state(ApplyState::Applying);
    let weak = window.as_weak();
    thread::spawn(move || {
        let (value, outcome, detail) = desktop_value(
            requested,
            |change| match change {
                TouchpadChange::Tap(tap) => tap.apply(),
                TouchpadChange::SwipeUp(on) => top_bar::TOUCHPAD.set_enabled(on),
            },
            || {
                Ok((
                    touchpad::taps_click()?,
                    ThreeFingerTap::current()?,
                    top_bar::TOUCHPAD.is_enabled()?,
                ))
            },
        );
        let _closed = weak.upgrade_in_event_loop(move |window| {
            let state = window.global::<TouchpadState>();
            if let Some((taps_click, tap, swipe_up)) = value {
                state.set_taps_click(taps_click);
                state.set_tap_right_click(tap == ThreeFingerTap::RightClick);
                state.set_swipe_up(swipe_up);
                state.set_loaded(true);
            }
            state.set_apply_state(outcome);
            state.set_error_detail(detail.into());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_readback_preserves_rejected_changes_and_initial_reads_do_not_write() {
        let (value, outcome, _) =
            desktop_value(None::<bool>, |_| panic!("unexpected write"), || Ok(true));
        assert_eq!(value, Some(true));
        assert!(outcome == ApplyState::Idle);
        let (value, outcome, detail) = desktop_value(
            Some(true),
            |_| Err(tillyos::Error::invalid("denied")),
            || Ok(false),
        );
        assert_eq!(value, Some(false));
        assert!(outcome == ApplyState::Failed);
        assert!(detail.contains("denied"));
    }

    #[test]
    fn startup_skips_hidden_pages() {
        assert!(!includes(Mode::Settings, SettingsPage::Appearance));
        assert!(!includes(Mode::FirstRun, SettingsPage::Touchpad));
        assert!(!includes(Mode::FirstRun, SettingsPage::Power));
        assert!(!includes(Mode::FirstRun, SettingsPage::Advanced));
        assert!(includes(Mode::Settings, SettingsPage::Power));
    }

    #[test]
    fn settings_lists_its_pages() {
        let none = Available {
            appearance: false,
            keyboard: false,
            firmware: false,
        };
        // The desktop's own settings handle appearance after the wizard.
        assert_eq!(
            pages(Mode::Settings, none),
            vec![
                SettingsPage::Keyboard,
                SettingsPage::Touchpad,
                SettingsPage::Power,
                SettingsPage::Advanced
            ]
        );
    }

    #[test]
    fn first_run_skips_what_this_computer_cannot_use() {
        let no_keyboard = Available {
            appearance: true,
            keyboard: false,
            firmware: true,
        };
        assert_eq!(
            pages(Mode::FirstRun, no_keyboard),
            vec![SettingsPage::Appearance]
        );
        let everything = Available {
            appearance: true,
            keyboard: true,
            firmware: true,
        };
        // Advanced settings are never part of the wizard.
        assert_eq!(
            pages(Mode::FirstRun, everything),
            vec![SettingsPage::Appearance, SettingsPage::Keyboard]
        );
    }
}
