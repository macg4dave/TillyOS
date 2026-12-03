//! The first-run wizard: once per user, at their first login, TillyOS
//! Settings opens its pages one at a time. An XDG autostart entry starts
//! `tillyos-settings first-run` at every login; a stamp file in the user's
//! configuration directory makes later logins exit straight away. The
//! autostart entry's `X-GNOME-Autostart-Condition` checks the same file, so
//! GNOME does not even start the program.

use std::fs;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result};

/// The stamp, relative to the configuration directory. The autostart entry
/// in `data/` names the same path.
const STAMP: &str = "tillyos/first-run-done";

/// The stamp's path: under `$XDG_CONFIG_HOME`, or `~/.config` when that is
/// unset or not absolute (as the XDG base directory specification says).
pub(crate) fn stamp_path(config_home: Option<&str>, home: Option<&str>) -> Result<PathBuf> {
    let config = match (config_home, home) {
        (Some(dir), _) if Path::new(dir).is_absolute() => PathBuf::from(dir),
        (_, Some(home)) if Path::new(home).is_absolute() => Path::new(home).join(".config"),
        _ => {
            return Err(Error::invalid(
                "cannot find the configuration directory: HOME is not set",
            ));
        }
    };
    Ok(config.join(STAMP))
}

/// The stamp for the user running this program.
pub(crate) fn user_stamp() -> Result<PathBuf> {
    let config_home = std::env::var("XDG_CONFIG_HOME").ok();
    let home = std::env::var("HOME").ok();
    stamp_path(config_home.as_deref(), home.as_deref())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_xdg_config_home() -> Result<()> {
        assert_eq!(
            stamp_path(Some("/cfg"), Some("/home/u"))?,
            PathBuf::from("/cfg/tillyos/first-run-done")
        );
        assert_eq!(
            stamp_path(None, Some("/home/u"))?,
            PathBuf::from("/home/u/.config/tillyos/first-run-done")
        );
        // A relative XDG_CONFIG_HOME is invalid and ignored.
        assert_eq!(
            stamp_path(Some("cfg"), Some("/home/u"))?,
            PathBuf::from("/home/u/.config/tillyos/first-run-done")
        );
        assert!(stamp_path(None, None).is_err());
        Ok(())
    }

    #[test]
    fn marks_done_once() -> Result<()> {
        let dir = tillyos::fsutil::TempDir::new("first-run-test")?;
        let stamp = stamp_path(None, dir.path().to_str())?;
        assert!(!is_done(&stamp));
        mark_done(&stamp)?;
        assert!(is_done(&stamp));
        // Marking again is harmless.
        mark_done(&stamp)?;
        Ok(())
    }
}
