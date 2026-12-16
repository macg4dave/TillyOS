//! Keeping power-profiles-daemon in step.
//!
//! GNOME's power menu, GLib's power-saver monitor (which GNOME Software,
//! localsearch and other apps use to hold back background work) and
//! GNOME's low-battery power saver all talk to power-profiles-daemon. On
//! ARM Chromebooks its placeholder driver changes no hardware, so TillyOS
//! applies the profile and power-profiles-daemon only reports it:
//!
//! | TillyOS  | power-profiles-daemon        |
//! |----------|------------------------------|
//! | Turbo    | balanced (explicit choice only) |
//! | Normal   | balanced (or performance)    |
//! | Balanced | balanced                     |
//! | Extreme  | power-saver                  |
//!
//! When power-profiles-daemon's profile changes from the desktop, systemd
//! runs `power sync` (tillyos-power-sync.path), which follows it.

use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

use super::Profile;
use super::engine::Saved;

const SERVICE: &str = "org.freedesktop.UPower.PowerProfiles";
const OBJECT: &str = "/org/freedesktop/UPower/PowerProfiles";
const INTERFACE: &str = "org.freedesktop.UPower.PowerProfiles";

/// power-profiles-daemon's name for `profile`.
pub(crate) fn name_for(profile: Profile) -> &'static str {
    match profile {
        Profile::Turbo | Profile::Normal | Profile::Balanced => "balanced",
        Profile::Extreme => "power-saver",
    }
}

/// True if power-profiles-daemon showing `active` matches `profile`.
pub(crate) fn agrees(active: &str, profile: Profile) -> bool {
    match profile {
        Profile::Turbo | Profile::Normal => active == "balanced" || active == "performance",
        Profile::Balanced => active == "balanced",
        Profile::Extreme => active == "power-saver",
    }
}

/// The TillyOS profile to switch to when power-profiles-daemon shows
/// `active`, or `None` to stay. Leaving power saver goes back to the
/// profile used before Extreme.
pub(crate) fn profile_to_follow(active: &str, saved: Saved) -> Option<Profile> {
    if agrees(active, saved.profile) {
        return None;
    }
    match active {
        "power-saver" => Some(Profile::Extreme),
        "balanced" if saved.profile == Profile::Extreme => Some(match saved.previous {
            Profile::Turbo | Profile::Extreme => Profile::Balanced,
            previous => previous,
        }),
        "balanced" => None,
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

/// Show `profile` in power-profiles-daemon, if it is running and does not
/// already agree.
pub(crate) fn follow_tillyos(profile: Profile) -> Result<()> {
    let Some(active) = active()? else {
        return Ok(());
    };
    if agrees(&active, profile) || held() {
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
        ])
        .arg(name_for(profile))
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

    fn saved(profile: Profile, previous: Profile) -> Saved {
        Saved {
            profile,
            previous,
            automatic: false,
        }
    }

    #[test]
    fn the_desktop_menu_is_followed_only_when_it_disagrees() {
        use Profile::*;
        // Choosing Power Saver from the desktop.
        assert_eq!(
            profile_to_follow("power-saver", saved(Normal, Normal)),
            Some(Extreme)
        );
        assert_eq!(
            profile_to_follow("power-saver", saved(Extreme, Balanced)),
            None
        );
        // Leaving Power Saver goes back to what was used before.
        assert_eq!(
            profile_to_follow("balanced", saved(Extreme, Balanced)),
            Some(Balanced)
        );
        assert_eq!(
            profile_to_follow("balanced", saved(Extreme, Normal)),
            Some(Normal)
        );
        // Balanced in the menu covers both Normal and Balanced.
        assert_eq!(profile_to_follow("balanced", saved(Normal, Normal)), None);
        assert_eq!(profile_to_follow("balanced", saved(Balanced, Normal)), None);
        assert_eq!(
            profile_to_follow("performance", saved(Balanced, Normal)),
            Some(Normal)
        );
        assert_eq!(
            profile_to_follow("performance", saved(Normal, Normal)),
            None
        );
        assert_eq!(profile_to_follow("turbo", saved(Normal, Normal)), None);
    }

    #[test]
    fn what_tillyos_sets_is_what_it_then_agrees_with() {
        // Otherwise sync would bounce the change back.
        for profile in Profile::ALL {
            assert!(agrees(name_for(profile), profile));
            assert_eq!(
                profile_to_follow(name_for(profile), saved(profile, Profile::Normal)),
                None
            );
        }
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
