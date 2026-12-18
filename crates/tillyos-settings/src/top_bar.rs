//! The GNOME top-bar integration: whether this user has each TillyOS GNOME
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
/// The battery time and power mode menu.
pub(crate) const POWER: Extension = Extension {
    uuid: "tillyos-power@tillyos.org",
};

const EXTENSIONS_DIR: &str = "/usr/share/gnome-shell/extensions";
const SCHEMA: &str = "org.gnome.shell";
const ENABLED: &str = "enabled-extensions";
const DISABLED: &str = "disabled-extensions";

impl Extension {
    /// True when this is a GNOME session and the extension is installed.
    pub(crate) fn is_available(&self) -> bool {
        desktop_session::current().is_some_and(|session| is_gnome(&session))
            && Path::new(EXTENSIONS_DIR).join(self.uuid).is_dir()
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
