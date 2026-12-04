//! Desktop identifiers exported by the graphical login session.

pub(crate) fn current() -> Option<String> {
    [
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "DESKTOP_SESSION",
    ]
    .into_iter()
    .filter_map(|name| std::env::var(name).ok())
    .find(|value| !value.trim().is_empty())
}

pub(crate) fn identifiers(session: &str) -> impl Iterator<Item = &str> {
    session
        .split(':')
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

pub(crate) const GNOME_IDENTIFIERS: &[&str] = &["GNOME", "GNOME-Classic"];

pub(crate) fn matches(desktop: &str, identifiers: &[&str]) -> bool {
    identifiers
        .iter()
        .any(|name| name.eq_ignore_ascii_case(desktop))
}
