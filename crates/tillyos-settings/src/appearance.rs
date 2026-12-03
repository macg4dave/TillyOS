//! Light or dark style, per user: GNOME's `color-scheme`, the same setting
//! GNOME Settings' Appearance page changes. Applications that follow the
//! desktop style switch at once.

use tillyos::error::Result;

use crate::gsettings;

const SCHEMA: &str = "org.gnome.desktop.interface";
const KEY: &str = "color-scheme";
/// GNOME Settings writes `default` for light, not `prefer-light`.
const LIGHT: &str = "'default'";
const DARK: &str = "'prefer-dark'";

/// True when this desktop has GNOME's style setting and the user may change it.
pub(crate) fn is_available() -> bool {
    gsettings::is_writable(SCHEMA, KEY)
}

/// True when the desktop prefers the dark style.
pub(crate) fn is_dark() -> Result<bool> {
    Ok(is_dark_value(&gsettings::get_string(SCHEMA, KEY)?))
}

pub(crate) fn set_dark(dark: bool) -> Result<()> {
    gsettings::set(SCHEMA, KEY, if dark { DARK } else { LIGHT })
}

/// Only `prefer-dark` is dark; `default` and `prefer-light` are light.
fn is_dark_value(value: &str) -> bool {
    value == "prefer-dark"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_prefer_dark_is_dark() {
        assert!(is_dark_value("prefer-dark"));
        assert!(!is_dark_value("default"));
        assert!(!is_dark_value("prefer-light"));
    }
}
