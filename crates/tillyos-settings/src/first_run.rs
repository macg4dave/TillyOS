//! The XDG autostart entry runs the wizard at login. A per-user stamp
//! for the current desktop makes subsequent logins exit before opening a window.

use std::fs;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result};

use crate::desktop_session;

const STAMPS: &str = "tillyos/first-run";

fn desktop_stamp(session: &str) -> String {
    let desktop = desktop_session::identifiers(session).next();
    let Some(desktop) = desktop else {
        return "unknown.done".into();
    };
    let desktop = desktop.to_ascii_lowercase();
    let desktop = match desktop.as_str() {
        "xfce4" => "xfce",
        "plasma" => "kde",
        other => other,
    };
    // Escape filename characters so desktop names cannot escape the stamp directory.
    let mut filename = String::from("desktop-");
    for byte in desktop.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') {
            filename.push(char::from(byte));
        } else {
            filename.push_str(&format!("%{byte:02x}"));
        }
    }
    filename.push_str(".done");
    filename
}

/// The stamp's path: under `$XDG_CONFIG_HOME`, or `~/.config` when that is
/// unset or not absolute (as the XDG base directory specification says).
fn stamp_path(config_home: Option<&str>, home: Option<&str>, session: &str) -> Result<PathBuf> {
    let config = match (config_home, home) {
        (Some(dir), _) if Path::new(dir).is_absolute() => PathBuf::from(dir),
        (_, Some(home)) if Path::new(home).is_absolute() => Path::new(home).join(".config"),
        _ => {
            return Err(Error::invalid(
                "cannot find the configuration directory: HOME is not set",
            ));
        }
    };
    Ok(config.join(STAMPS).join(desktop_stamp(session)))
}

/// The stamp for the user running this program.
pub(crate) fn user_stamp() -> Result<PathBuf> {
    let config_home = std::env::var("XDG_CONFIG_HOME").ok();
    let home = std::env::var("HOME").ok();
    let session = desktop_session::current().unwrap_or_default();
    stamp_path(config_home.as_deref(), home.as_deref(), &session)
}

pub(crate) fn is_done(stamp: &Path) -> bool {
    stamp.exists()
}

/// Record that the wizard has run, so it does not open again. It records
/// nothing about the choices; the settings themselves hold those.
pub(crate) fn mark_done(stamp: &Path) -> Result<()> {
    if let Some(parent) = stamp.parent() {
        fs::create_dir_all(parent).at(parent)?;
    }
    fs::write(stamp, b"").at(stamp)
}

/// The wizard runs per desktop, but offer software only once per user.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn claim_software(stamp: &Path) -> bool {
    fs::File::create_new(stamp.with_file_name("software.done")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_only_once_across_desktops() -> Result<()> {
        let dir = tillyos::fsutil::TempDir::new("software-login")?;
        assert!(claim_software(&dir.path().join("desktop-gnome.done")));
        assert!(!claim_software(&dir.path().join("desktop-xfce.done")));
        Ok(())
    }

    #[test]
    fn follows_xdg_config_home() -> Result<()> {
        let dir = tillyos::fsutil::TempDir::new("first-run-paths")?;
        let config = dir.path().join("cfg");
        let home = dir.path().join("home");
        assert_eq!(
            stamp_path(config.to_str(), home.to_str(), "XFCE")?,
            config.join("tillyos/first-run/desktop-xfce.done")
        );
        assert_eq!(
            stamp_path(None, home.to_str(), "GNOME")?,
            home.join(".config/tillyos/first-run/desktop-gnome.done")
        );
        // A relative XDG_CONFIG_HOME is invalid and ignored.
        assert_eq!(
            stamp_path(Some("cfg"), home.to_str(), "KDE")?,
            home.join(".config/tillyos/first-run/desktop-kde.done")
        );
        assert!(stamp_path(None, None, "GNOME").is_err());
        Ok(())
    }

    #[test]
    fn marks_done_once_per_desktop() -> Result<()> {
        let dir = tillyos::fsutil::TempDir::new("first-run-test")?;
        let stamp = stamp_path(None, dir.path().to_str(), "XFCE")?;
        let other = stamp_path(None, dir.path().to_str(), "KDE")?;
        let legacy = dir.path().join(".config/tillyos/first-run-done");
        mark_done(&legacy)?;
        assert!(!is_done(&stamp));
        mark_done(&stamp)?;
        assert!(is_done(&stamp));
        assert!(!is_done(&other));
        // Marking again is harmless.
        mark_done(&stamp)?;
        Ok(())
    }

    #[test]
    fn normalizes_desktop_identifiers_and_escapes_paths() {
        assert_eq!(desktop_stamp("Xfce4"), desktop_stamp("XFCE"));
        assert_eq!(desktop_stamp("GNOME:Other"), desktop_stamp("GNOME"));
        assert_eq!(desktop_stamp("Plasma"), desktop_stamp("KDE"));
        assert_eq!(desktop_stamp("../XFCE"), "desktop-%2e%2e%2fxfce.done");
    }
}
