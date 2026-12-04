//! The GNOME top-bar integration: whether this user has the TillyOS GNOME
//! Shell extension on.
//!
//! The extension (`gnome-shell/`, installed with this program) is GJS, as
//! GNOME Shell requires; it only shows state and calls `tillyos-settings`.
//! Turning it on or off edits the user's `org.gnome.shell` extension lists
//! with `gsettings`. Unlike `gnome-extensions enable`, that also works before
//! a newly installed extension is known to the running shell, which on
//! Wayland is not until the user logs in again.

use std::path::Path;

use tillyos::error::Result;

use crate::{desktop_session, gsettings};

pub(crate) const EXTENSION_UUID: &str = "tillyos-settings@tillyos.org";
const EXTENSION_DIR: &str = "/usr/share/gnome-shell/extensions/tillyos-settings@tillyos.org";
const SCHEMA: &str = "org.gnome.shell";
const ENABLED: &str = "enabled-extensions";
const DISABLED: &str = "disabled-extensions";

/// True when this is a GNOME session and the extension is installed.
pub(crate) fn is_available() -> bool {
    desktop_session::current().is_some_and(|session| is_gnome(&session))
        && Path::new(EXTENSION_DIR).is_dir()
}

fn is_gnome(session: &str) -> bool {
    desktop_session::identifiers(session)
        .any(|desktop| desktop_session::matches(desktop, desktop_session::GNOME_IDENTIFIERS))
}

/// True when the extension is on for this user. GNOME runs an extension
/// that is enabled and not also listed as disabled.
pub(crate) fn is_enabled() -> Result<bool> {
    let uuid = EXTENSION_UUID.to_owned();
    Ok(read_list(ENABLED)?.contains(&uuid) && !read_list(DISABLED)?.contains(&uuid))
}

/// Turn the extension on or off for this user.
pub(crate) fn set_enabled(on: bool) -> Result<()> {
    let (add_to, remove_from) = if on {
        (ENABLED, DISABLED)
    } else {
        (DISABLED, ENABLED)
    };
    update_list(remove_from, |list| {
        list.retain(|uuid| uuid != EXTENSION_UUID)
    })?;
    update_list(add_to, |list| {
        if !list.iter().any(|uuid| uuid == EXTENSION_UUID) {
            list.push(EXTENSION_UUID.to_owned());
        }
    })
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
