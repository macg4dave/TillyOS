//! Per-user appearance settings for the active desktop session.

mod gnome;
mod xfce;

use tillyos::error::{Error, Result};

use crate::desktop_session;

struct Backend {
    desktops: &'static [&'static str],
    is_available: fn() -> bool,
    is_dark: fn() -> Result<bool>,
    set_dark: fn(bool) -> Result<()>,
}

// Register each desktop's identifiers and settings operations here.
const BACKENDS: &[Backend] = &[
    Backend {
        desktops: &["GNOME", "GNOME-Classic"],
        is_available: gnome::is_available,
        is_dark: gnome::is_dark,
        set_dark: gnome::set_dark,
    },
    Backend {
        desktops: &["XFCE", "Xfce4"],
        is_available: xfce::is_available,
        is_dark: xfce::is_dark,
        set_dark: xfce::set_dark,
    },
];

fn backend_for(session: &str) -> Option<&'static Backend> {
    session.split(':').find_map(|desktop| {
        BACKENDS.iter().find(|backend| {
            backend
                .desktops
                .iter()
                .any(|name| name.eq_ignore_ascii_case(desktop.trim()))
        })
    })
}

fn active_backend() -> Option<&'static Backend> {
    let session = desktop_session::current()?;
    backend_for(&session)
}

pub(crate) fn is_available() -> bool {
    active_backend().is_some_and(|backend| (backend.is_available)())
}

pub(crate) fn is_dark() -> Result<bool> {
    let backend = active_backend().ok_or_else(unsupported_desktop)?;
    (backend.is_dark)()
}

pub(crate) fn set_dark(dark: bool) -> Result<()> {
    let backend = active_backend().ok_or_else(unsupported_desktop)?;
    (backend.set_dark)(dark)
}

fn unsupported_desktop() -> Error {
    Error::invalid("appearance settings are unavailable for this desktop session")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_backend_from_desktop_identifiers() {
        assert_eq!(
            backend_for("Xfce").map(|backend| backend.desktops),
            Some(&["XFCE", "Xfce4"][..])
        );
        assert_eq!(
            backend_for("GNOME-Classic:GNOME").map(|backend| backend.desktops),
            Some(&["GNOME", "GNOME-Classic"][..])
        );
        assert!(backend_for("KDE").is_none());
        assert!(backend_for("").is_none());
    }
}
