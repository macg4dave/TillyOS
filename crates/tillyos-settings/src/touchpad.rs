//! What a three-finger tap on the touchpad does, per user: GNOME's
//! `tap-button-map`, which GNOME Settings does not show. GNOME offers two
//! maps, so choosing a right click for three fingers gives two fingers the
//! middle click.

use tillyos::error::Result;

use crate::gsettings;

const SCHEMA: &str = "org.gnome.desktop.peripherals.touchpad";
const TAP_MAP: &str = "tap-button-map";
const TAP_TO_CLICK: &str = "tap-to-click";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThreeFingerTap {
    MiddleClick,
    RightClick,
}

impl ThreeFingerTap {
    pub(crate) fn current() -> Result<Self> {
        Ok(Self::from_map(&gsettings::get_string(SCHEMA, TAP_MAP)?))
    }

    pub(crate) fn apply(self) -> Result<()> {
        gsettings::set(SCHEMA, TAP_MAP, &format!("'{}'", self.map()))
    }

    /// The map names the buttons for one, two and three fingers. GNOME's
    /// `default` is the same as `lrm`.
    fn from_map(map: &str) -> Self {
        if map == "lmr" {
            Self::RightClick
        } else {
            Self::MiddleClick
        }
    }

    fn map(self) -> &'static str {
        match self {
            Self::MiddleClick => "default",
            Self::RightClick => "lmr",
        }
    }
}

/// Without tap to click, taps do nothing.
pub(crate) fn taps_click() -> Result<bool> {
    gsettings::get_bool(SCHEMA, TAP_TO_CLICK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_finger_tap_follows_gnomes_button_map() {
        assert_eq!(ThreeFingerTap::from_map("lrm"), ThreeFingerTap::MiddleClick);
        for tap in [ThreeFingerTap::MiddleClick, ThreeFingerTap::RightClick] {
            assert_eq!(ThreeFingerTap::from_map(tap.map()), tap);
        }
    }
}
