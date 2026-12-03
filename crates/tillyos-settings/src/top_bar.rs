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
use tillyos::process::Cmd;

pub(crate) const EXTENSION_UUID: &str = "tillyos-settings@tillyos.org";
const EXTENSION_DIR: &str = "/usr/share/gnome-shell/extensions/tillyos-settings@tillyos.org";
const SCHEMA: &str = "org.gnome.shell";
const ENABLED: &str = "enabled-extensions";
const DISABLED: &str = "disabled-extensions";

/// True when this is a GNOME session and the extension is installed.
pub(crate) fn is_available() -> bool {
    let gnome = std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|desktops| desktops.split(':').any(|desktop| desktop == "GNOME"));
    gnome && Path::new(EXTENSION_DIR).is_dir()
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
    let text = Cmd::new("gsettings").args(["get", SCHEMA, key]).text()?;
    parse_string_array(&text).ok_or_else(|| {
        tillyos::Error::invalid(format!("{SCHEMA} {key}: unexpected value {text:?}"))
    })
}

fn update_list(key: &str, change: impl FnOnce(&mut Vec<String>)) -> Result<()> {
    let mut list = read_list(key)?;
    let before = list.clone();
    change(&mut list);
    if list == before {
        return Ok(());
    }
    Cmd::new("gsettings")
        .args(["set", SCHEMA, key, &format_string_array(&list)])
        .run()
}

/// Parse a GVariant string array as `gsettings get` prints it
/// (`@as []` or `['a', 'b']`). `None` for anything else.
fn parse_string_array(text: &str) -> Option<Vec<String>> {
    let text = text.trim();
    let text = text.strip_prefix("@as ").unwrap_or(text);
    let inner = text.strip_prefix('[')?.strip_suffix(']')?.trim();
    if inner.is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|item| {
            let item = item.trim();
            item.strip_prefix('\'')
                .and_then(|item| item.strip_suffix('\''))
                .or_else(|| {
                    item.strip_prefix('"')
                        .and_then(|item| item.strip_suffix('"'))
                })
                .filter(|item| !item.contains(['\'', '"', '\\']))
                .map(str::to_owned)
        })
        .collect()
}

/// Format a GVariant string array for `gsettings set`. Extension UUIDs
/// never contain quotes or backslashes (`parse_string_array` refuses them).
fn format_string_array(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();
    format!("[{}]", quoted.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_gsettings_prints() {
        assert_eq!(parse_string_array("@as []\n"), Some(vec![]));
        assert_eq!(parse_string_array("[]"), Some(vec![]));
        assert_eq!(
            parse_string_array("['a@b.org', 'tillyos-settings@tillyos.org']\n"),
            Some(vec!["a@b.org".to_owned(), EXTENSION_UUID.to_owned()])
        );
    }

    #[test]
    fn refuses_values_it_cannot_round_trip() {
        assert_eq!(parse_string_array("nothing"), None);
        assert_eq!(parse_string_array("['it\\'s']"), None);
        assert_eq!(parse_string_array("[a]"), None);
    }

    #[test]
    fn formats_for_gsettings_set() {
        let items = vec!["a@b.org".to_owned(), EXTENSION_UUID.to_owned()];
        assert_eq!(
            format_string_array(&items),
            "['a@b.org', 'tillyos-settings@tillyos.org']"
        );
        assert_eq!(
            parse_string_array(&format_string_array(&items)),
            Some(items)
        );
        assert_eq!(format_string_array(&[]), "[]");
    }
}
