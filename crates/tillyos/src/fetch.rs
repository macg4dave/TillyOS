//! HTTPS downloads through curl (Debian package), refusing any non-HTTPS hop.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result, ensure};
use crate::fsutil::{TempDir, path_occupied, sha256_file};
use crate::process::Cmd;

/// Download `url` to `destination`. Implementations must refuse non-HTTPS
/// URLs and redirects, and must not leave `destination` behind on failure.
pub trait Fetch {
    fn fetch(&self, url: &str, destination: &Path) -> Result<()>;
}

/// Verify a pinned download before adding it to the cache. A concurrent
/// publisher can occupy the destination first, in which case verify its file.
pub(crate) fn cached(
    cache: &Path,
    name: &str,
    url: &str,
    sha256: &str,
    size: Option<u64>,
    fetch: &dyn Fetch,
) -> Result<PathBuf> {
    fs::create_dir_all(cache).at(cache)?;
    let path = cache.join(name);
    let verify = |file: &Path| -> Result<()> {
        if let Some(size) = size {
            ensure(fs::metadata(file).at(file)?.len() == size, || {
                format!("{} size differs from the pin", file.display())
            })?;
        }
        ensure(sha256_file(file)? == sha256, || {
            format!("{} SHA256 mismatch", file.display())
        })
    };
    if !path_occupied(&path)? {
        let staged = TempDir::new_in(cache, ".download-")?;
        let file = staged.path().join(name);
        fetch.fetch(url, &file)?;
        verify(&file)?;
        match fs::hard_link(&file, &path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).at(&path),
        }
    }
    verify(&path)?;
    Ok(path)
}

pub struct Curl;

fn curl_command(url: &str, destination: &Path) -> Cmd {
    Cmd::new("curl")
        .arg("--disable")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        // A DVD build makes thousands of downloads; one DNS or connection
        // hiccup must not fail it. Every pinned file is hash-checked anyway.
        .args(["--retry", "5", "--retry-delay", "2", "--retry-all-errors"])
        .args(["--max-time", "3600", "--output"])
        .arg(destination)
        .arg(url)
}

impl Fetch for Curl {
    fn fetch(&self, url: &str, destination: &Path) -> Result<()> {
        require_https(url)?;
        let result = curl_command(url, destination).run();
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
    fn curl_ignores_user_configuration() -> Result<()> {
        let home = TempDir::new("tillyos-curl-")?;
        let redirected = home.path().join("redirected-stderr");
        crate::fsutil::write(
            &home.path().join(".curlrc"),
            format!("stderr = \"{}\"\n", redirected.display()),
        )?;
        let target = home.path().join("download");
        // The missing host fails local URL parsing before any network access.
        // If curl reads the fixture, it sends the error to the configured file.
        let result = curl_command("https://", &target)
            .env("CURL_HOME", home.path())
            .run();
        assert!(matches!(
            result,
            Err(Error::Command { detail, .. }) if detail.contains("curl: (3)")
        ));
        assert!(!redirected.exists());
        assert!(!target.exists());
        Ok(())
    }

    #[test]
    fn non_https_is_refused_before_any_network_use() {
        let target = std::env::temp_dir().join("tillyos-never-written");
        assert!(Curl.fetch("http://example.invalid/x", &target).is_err());
        assert!(Curl.fetch("ftp://example.invalid/x", &target).is_err());
        assert!(!target.exists());
    }
}
