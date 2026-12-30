//! The GNOME Shell integration: whether this user has each TillyOS GNOME
//! Shell extension on. Each has its own switch, so they are separate.
//!
//! The extensions (`gnome-shell/`, installed with this program) are GJS, as
//! GNOME Shell requires; they only show state and call `tillyos-settings`.
//! Turning one on or off edits the user's `org.gnome.shell` extension lists
//! with `gsettings`. Unlike `gnome-extensions enable`, that also works before
//! a newly installed extension is known to the running shell, which on
//! Wayland is not until the user logs in again.

use std::path::Path;

use tillyos::error::Result;

use crate::{desktop_session, gsettings};

/// An extension this program installs.
pub(crate) struct Extension {
    uuid: &'static str,
}

/// The Keyboard tile and icon.
pub(crate) const KEYBOARD: Extension = Extension {
    uuid: "tillyos-settings@tillyos.org",
};
/// The battery indicator and power mode menu.
pub(crate) const POWER: Extension = Extension {
    uuid: "tillyos-power@tillyos.org",
};
/// Swiping up with three fingers to show the overview.
pub(crate) const TOUCHPAD: Extension = Extension {
    uuid: "tillyos-touchpad@tillyos.org",
};

const EXTENSIONS_DIR: &str = "/usr/share/gnome-shell/extensions";
const SCHEMA: &str = "org.gnome.shell";
/// data/org.tillyos.power-indicator.gschema.xml.
const POWER_SCHEMA: &str = "org.tillyos.power-indicator";
const ENABLED: &str = "enabled-extensions";
const DISABLED: &str = "disabled-extensions";

impl Extension {
    /// True when this is a GNOME session and the extension is installed.
    pub(crate) fn is_available(&self) -> bool {
        is_gnome_session() && Path::new(EXTENSIONS_DIR).join(self.uuid).is_dir()
    }

    /// True when the extension is on for this user. GNOME runs an extension
    /// that is enabled and not also listed as disabled.
    pub(crate) fn is_enabled(&self) -> Result<bool> {
        let uuid = self.uuid.to_owned();
        Ok(read_list(ENABLED)?.contains(&uuid) && !read_list(DISABLED)?.contains(&uuid))
    }

    /// Turn the extension on or off for this user.
    pub(crate) fn set_enabled(&self, on: bool) -> Result<()> {
        let (add_to, remove_from) = if on {
            (ENABLED, DISABLED)
        } else {
            (DISABLED, ENABLED)
        };
        update_list(remove_from, |list| list.retain(|uuid| uuid != self.uuid))?;
        update_list(add_to, |list| {
            if !list.iter().any(|uuid| uuid == self.uuid) {
                list.push(self.uuid.to_owned());
            }
        })
    }
}

/// The power indicator, and the parts it can show.
#[derive(Clone, Copy)]
pub(crate) enum PowerPart {
    Indicator,
    Icon,
    Time,
}

impl PowerPart {
    /// The indicator's own setting for a part. The whole indicator has none:
    /// it shows when its extension is on.
    fn key(self) -> Option<&'static str> {
        match self {
            PowerPart::Indicator => None,
            PowerPart::Icon => Some("show-icon"),
            PowerPart::Time => Some("show-time"),
        }
    }

    pub(crate) fn is_shown(self) -> Result<bool> {
        match self.key() {
            Some(key) => gsettings::get_bool(POWER_SCHEMA, key),
            None => POWER.is_enabled(),
        }
    }

    pub(crate) fn set_shown(self, on: bool) -> Result<()> {
        match self.key() {
            Some(key) => gsettings::set(POWER_SCHEMA, key, if on { "true" } else { "false" }),
            None => POWER.set_enabled(on),
        }
    }
}

/// True when the user is logged in to GNOME.
pub(crate) fn is_gnome_session() -> bool {
    desktop_session::current().is_some_and(|session| is_gnome(&session))
}

fn is_gnome(session: &str) -> bool {
    desktop_session::identifiers(session)
        .any(|desktop| desktop_session::matches(desktop, desktop_session::GNOME_IDENTIFIERS))
}
fn read_list(key: &str) -> Result<Vec<String>> {
    gsettings::get_string_array(SCHEMA, key)
}

fn update_list(key: &str, change: impl FnOnce(&mut Vec<String>)) -> Result<()> {
    let mut list = read_list(key)?;
    let before = list.clone();
    change(&mut list);
    if list == before {
        return Ok(());
    }
    gsettings::set(SCHEMA, key, &gsettings::format_string_array(&list))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_gnome_desktop_identifiers() {
        assert!(is_gnome("ubuntu: gnome "));
        assert!(is_gnome("GNOME-Classic"));
        assert!(!is_gnome("XFCE:KDE"));
    }
}
