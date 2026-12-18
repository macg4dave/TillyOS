//! Why an install or removal did not finish, in terms the window can explain
//! to anyone: read from APT's, dpkg's and the downloader's own messages,
//! which the installer runs in the C locale so they can be recognised. The
//! messages themselves stay available in the details view.

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Problem {
    /// A download failed: no network, or a server was unreachable.
    Network,
    /// The downloaded file did not match the expected checksum.
    Integrity,
    /// Another program holds the package system's lock.
    Busy,
    /// The disk is full.
    Space,
    /// dpkg was interrupted earlier and needs `dpkg --configure -a`.
    Interrupted,
    /// A package is not in any configured archive.
    Unavailable,
    /// The packages conflict with what is installed.
    Conflict,
    /// Removing it would remove these other packages too.
    Needed(Vec<String>),
    /// What is installed of it belongs to the base system.
    System,
    /// Something the window does not recognise; the details say what.
    Unknown,
}

/// What a line of output tells about a failure, if anything.
pub(crate) fn from_line(line: &str) -> Option<Problem> {
    const PATTERNS: &[(&str, Problem)] = &[
        ("Could not get lock", Problem::Busy),
        ("Unable to acquire the dpkg frontend lock", Problem::Busy),
        ("dpkg status database is locked", Problem::Busy),
        ("dpkg frontend lock was locked by", Problem::Busy),
        ("dpkg database lock was locked by", Problem::Busy),
        ("You don't have enough free space", Problem::Space),
        ("No space left on device", Problem::Space),
        ("dpkg was interrupted", Problem::Interrupted),
        ("Hash Sum mismatch", Problem::Integrity),
        ("404  Not Found", Problem::Unavailable),
        ("404 Not Found", Problem::Unavailable),
        ("Temporary failure resolving", Problem::Network),
        ("Could not resolve", Problem::Network),
        ("Failed to fetch", Problem::Network),
        ("Unable to connect", Problem::Network),
        ("Could not connect", Problem::Network),
        ("Connection timed out", Problem::Network),
        ("Network is unreachable", Problem::Network),
        ("Unable to locate package", Problem::Unavailable),
        ("has no installation candidate", Problem::Unavailable),
        ("is not available, but is referred to", Problem::Unavailable),
        ("Unmet dependencies", Problem::Conflict),
        ("held broken packages", Problem::Conflict),
        ("dependency problems", Problem::Conflict),
    ];
    PATTERNS
        .iter()
        .find(|(pattern, _)| line.contains(pattern))
        .map(|(_, problem)| problem.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apt_messages_become_problems() {
        for (line, problem) in [
            (
                "E: Failed to fetch https://example.invalid/chat.deb  404  Not Found",
                Problem::Unavailable,
            ),
            (
                "dpkg: error: dpkg frontend lock was locked by apt process with pid 123",
                Problem::Busy,
            ),
            (
                "dpkg: error: dpkg database lock was locked by another process",
                Problem::Busy,
            ),
            (
                "E: Failed to fetch https://example.invalid/app.deb Hash Sum mismatch",
                Problem::Integrity,
            ),
            (
                "E: Failed to fetch https://deb.debian.org/pool/main/v/vlc.deb  Temporary failure resolving 'deb.debian.org'",
                Problem::Network,
            ),
            (
                "E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 1234 (apt-get)",
                Problem::Busy,
            ),
            (
                "E: You don't have enough free space in /var/cache/apt/archives/.",
                Problem::Space,
            ),
            (
                "E: dpkg was interrupted, you must manually run 'dpkg --configure -a' to correct the problem.",
                Problem::Interrupted,
            ),
            (
                "E: Unable to locate package mailspring",
                Problem::Unavailable,
            ),
            (
                "E: Unable to correct problems, you have held broken packages.",
                Problem::Conflict,
            ),
        ] {
            assert_eq!(from_line(line), Some(problem), "{line}");
        }
        assert_eq!(from_line("Setting up vlc (3.0.21-1) ..."), None);
    }
}
