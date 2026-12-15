//! The per-user part of a profile, made by the window as the user when the
//! user picks a profile, never at boot, resume or sync:
//!
//! - **Brightness.** Choosing Extreme lowers the screen once, to the
//!   profile's level, if it is brighter. Nothing ever sets it again, so the
//!   brightness keys and the desktop's slider work as before.
//! - **Animations.** Extreme turns the desktop's animations off and leaves
//!   a marker; leaving Extreme turns them on again only if the marker is
//!   there and they are still off. A user who turned animations off
//!   themselves keeps that.

use std::path::{Path, PathBuf};

use tillyos::error::{Error, Result};
use tillyos::fsutil;
use tillyos::process::Cmd;

use super::caps::Backlight;
use crate::gsettings;

const ANIMATIONS: (&str, &str) = ("org.gnome.desktop.interface", "enable-animations");

/// The brightness to lower to, or `None` if the screen is already as dim.
/// Never zero, which turns some panels off.
pub(crate) fn lowered_brightness(current: u32, max: u32, percent: u32) -> Option<u32> {
    let target = (u64::from(max) * u64::from(percent)).div_ceil(100).max(1);
    let target = u32::try_from(target).unwrap_or(max);
    (current > target).then_some(target)
}

/// Lower the backlight through logind, which lets the session's user change
/// it without root. The desktop sees the change and moves its slider.
pub(crate) fn lower_brightness(backlight: &Backlight, percent: u32) -> Result<()> {
    let path = backlight.dir.join("brightness");
    let current: u32 = fsutil::read_text(&path)?
        .trim()
        .parse()
        .map_err(|_| Error::invalid(format!("{}: not a number", path.display())))?;
    let Some(target) = lowered_brightness(current, backlight.max, percent) else {
        return Ok(());
    };
    Cmd::new("busctl")
        .args([
            "--system",
            "call",
            "org.freedesktop.login1",
            "/org/freedesktop/login1/session/auto",
            "org.freedesktop.login1.Session",
            "SetBrightness",
            "ssu",
            "backlight",
        ])
        .arg(&backlight.name)
        .arg(target.to_string())
        .run()
}

/// Where the marker lives: `$XDG_STATE_HOME/tillyos`.
fn marker() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/state")))?;
    Some(state.join("tillyos/power-animations-off"))
}

/// Turn animations off for Extreme, remembering that TillyOS did it.
pub(crate) fn animations_off() -> Result<()> {
    let (schema, key) = ANIMATIONS;
    if !gsettings::is_writable(schema, key) || gsettings::get(schema, key)? != "true" {
        return Ok(());
    }
    let marker = marker().ok_or_else(|| Error::invalid("no home directory"))?;
    super::engine::ensure_parent(&marker)?;
    fsutil::write(
        &marker,
        "TillyOS Settings turned animations off for Extreme.\n",
    )?;
    gsettings::set(schema, key, "false")
}

/// Turn animations back on after Extreme, if TillyOS turned them off.
pub(crate) fn animations_restore() -> Result<()> {
    let Some(marker) = marker().filter(|m| m.exists()) else {
        return Ok(());
    };
    let (schema, key) = ANIMATIONS;
    let result = if gsettings::is_writable(schema, key) && gsettings::get(schema, key)? == "false" {
        gsettings::set(schema, key, "true")
    } else {
        Ok(())
    };
    std::fs::remove_file(&marker)
        .map_err(|e| Error::invalid(format!("{}: {e}", marker.display())))?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_is_only_ever_lowered() {
        // 5% of 1023 is 51.15: round up so the screen stays readable.
        assert_eq!(lowered_brightness(577, 1023, 5), Some(52));
        // Already dimmer: a user's own choice is kept.
        assert_eq!(lowered_brightness(40, 1023, 5), None);
        assert_eq!(lowered_brightness(52, 1023, 5), None);
        // Never zero.
        assert_eq!(lowered_brightness(10, 10, 1), Some(1));
        assert_eq!(lowered_brightness(1, 10, 1), None);
    }
}
