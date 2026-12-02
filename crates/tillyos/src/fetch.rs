//! HTTPS downloads through curl (Debian package), refusing any non-HTTPS hop.

use std::path::Path;

use crate::error::{Error, Result};
use crate::process::Cmd;

/// Download `url` to `destination`. Implementations must refuse non-HTTPS
/// URLs and redirects, and must not leave `destination` behind on failure.
pub trait Fetch {
    fn fetch(&self, url: &str, destination: &Path) -> Result<()>;
}

pub struct Curl;

impl Fetch for Curl {
    fn fetch(&self, url: &str, destination: &Path) -> Result<()> {
        require_https(url)?;
        let result = Cmd::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--proto-redir", "=https"])
            .args(["--max-time", "3600", "--output"])
            .arg(destination)
            .arg(url)
            .run();
        if result.is_err() {
            let _ = std::fs::remove_file(destination);
        }
        result
    }
}

pub fn require_https(url: &str) -> Result<()> {
    if url.starts_with("https://") {
        Ok(())
    } else {
        Err(Error::invalid(format!(
            "refusing non-HTTPS download: {url}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_https_is_refused_before_any_network_use() {
        let target = std::env::temp_dir().join("tillyos-never-written");
        assert!(Curl.fetch("http://example.invalid/x", &target).is_err());
        assert!(Curl.fetch("ftp://example.invalid/x", &target).is_err());
        assert!(!target.exists());
    }
}
