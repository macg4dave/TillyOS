//! Keeping power-profiles-daemon, and so the desktop, out of power saving.
//!
//! The TillyOS modes do the power saving. power-profiles-daemon always shows
//! balanced, in every mode: in its power-saver profile GNOME dims the screen
//! after a short idle, even with `idle-dim` off, and brightens it again at
//! the next key press. The daemon keeps running, because without it GNOME
//! does the same whenever the battery is low. On ARM Chromebooks its
//! placeholder driver changes no hardware.
//!
//! A profile picked in GNOME Settings is still a choice. systemd then runs
//! `power sync` (tillyos-power-sync.path), which switches to the matching
//! TillyOS mode and shows balanced again.

use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

use super::Profile;

const SERVICE: &str = "org.freedesktop.UPower.PowerProfiles";
const OBJECT: &str = "/org/freedesktop/UPower/PowerProfiles";
const INTERFACE: &str = "org.freedesktop.UPower.PowerProfiles";
const BALANCED: &str = "balanced";

/// The TillyOS mode that power-profiles-daemon showing `active` asks for.
/// Balanced is what TillyOS itself shows, so it asks for nothing.
pub(crate) fn requested(active: &str) -> Option<Profile> {
    match active {
        "power-saver" => Some(Profile::Extreme),
        "performance" => Some(Profile::Normal),
        _ => None,
    }
}

/// power-profiles-daemon's active profile, or `None` if it is not running.
/// Never starts it.
pub(crate) fn active() -> Result<Option<String>> {
    let output = busctl()
        .args(["get-property", SERVICE, OBJECT, INTERFACE, "ActiveProfile"])
        .capture()?;
    // Not running, or no system bus: nothing to keep in step.
    if !output.status.success() {
        return Ok(None);
    }
    let output = String::from_utf8_lossy(&output.stdout);
    parse_string_property(&output)
        .map(Some)
        .ok_or_else(|| Error::invalid(format!("unexpected ActiveProfile {output:?}")))
}

/// Show balanced in power-profiles-daemon, if it is running.
pub(crate) fn keep_balanced() -> Result<()> {
    let Some(active) = active()? else {
        return Ok(());
    };
    if active == BALANCED || held() {
        return Ok(());
    }
    busctl()
        .args([
            "set-property",
            SERVICE,
            OBJECT,
            INTERFACE,
            "ActiveProfile",
            "s",
            BALANCED,
        ])
        .run()
}

/// Changing ActiveProfile while an application holds it releases the hold.
pub(super) fn held() -> bool {
    busctl()
        .args([
            "get-property",
            SERVICE,
            OBJECT,
            INTERFACE,
            "ActiveProfileHolds",
        ])
        .text()
        .is_ok_and(|output| {
            output
                .split_whitespace()
                .nth(1)
                .and_then(|count| count.parse::<u32>().ok())
                .is_some_and(|count| count > 0)
        })
}

fn busctl() -> Cmd {
    Cmd::new("busctl").args(["--system", "--auto-start=no"])
}

/// `s "balanced"` → `balanced`.
fn parse_string_property(output: &str) -> Option<String> {
    let value = output.trim().strip_prefix("s ")?;
    let value = value.strip_prefix('"')?.strip_suffix('"')?;
    value
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b == b'-')
        .then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_choice_made_on_the_desktop_asks_for_a_mode() {
        assert_eq!(requested("power-saver"), Some(Profile::Extreme));
        assert_eq!(requested("performance"), Some(Profile::Normal));
        // What TillyOS shows must not come back as a request.
        assert_eq!(requested(BALANCED), None);
        assert_eq!(requested("turbo"), None);
    }

    #[test]
    fn busctl_output_is_parsed_strictly() {
        assert_eq!(
            parse_string_property("s \"power-saver\"\n").as_deref(),
            Some("power-saver")
        );
        assert_eq!(parse_string_property("s \"a b\""), None);
        assert_eq!(parse_string_property("u 3"), None);
    }
}
