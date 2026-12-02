//! Repository layout and typed pin files.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil;

const MARKER: &str = "systems/chromebook_corsola/installer.lock.json";

/// Paths of one repository checkout (or a test fixture shaped like one).
#[derive(Clone, Debug)]
pub struct Repo {
    pub root: PathBuf,
}

impl Repo {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Repo { root: root.into() }
    }

    /// Find the checkout containing `start` by walking up to the pin file.
    pub fn discover(start: &Path) -> Result<Self> {
        start
            .ancestors()
            .find(|dir| dir.join(MARKER).is_file())
            .map(Repo::new)
            .ok_or_else(|| {
                Error::invalid(format!(
                    "not inside a TillyOS checkout (no {MARKER} above {})",
                    start.display()
                ))
            })
    }

    pub fn policy(&self) -> PathBuf {
        self.root.join("systems/chromebook_corsola/installer")
    }

    pub fn overlay(&self) -> PathBuf {
        self.policy().join("overlay")
    }

    /// Ignored directory for pinned inputs and generated images.
    pub fn output(&self) -> PathBuf {
        self.root.join("build/images")
    }

    pub fn installer_lock(&self) -> Result<InstallerLock> {
        load_json(&self.root.join(MARKER))
    }

    pub fn firmware_lock(&self) -> Result<FirmwareLock> {
        load_json(&self.policy().join("firmware.lock.json"))
    }
}

/// Pinned official Debian Installer image.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InstallerLock {
    pub version: String,
    pub base_url: String,
    pub checksums_sha256: String,
    pub image: String,
    pub compressed_sha256: String,
    pub raw_sha256: String,
    pub raw_size: u64,
}

/// Pinned Debian firmware package.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FirmwareLock {
    pub package: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
}

impl FirmwareLock {
    /// The package file name taken from the pinned URL.
    pub fn file_name(&self) -> Result<&str> {
        self.url
            .rsplit('/')
            .next()
            .filter(|name| name.ends_with(".deb") && !name.contains(".."))
            .ok_or_else(|| Error::invalid(format!("unexpected firmware URL {}", self.url)))
    }
}

pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fsutil::read_text(path)?;
    serde_json::from_str(&text)
        .map_err(|e| Error::invalid(format!("{}: invalid JSON: {e}", path.display())))
}

pub fn to_json<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string_pretty(value)
        .map(|text| text + "\n")
        .map_err(|e| Error::invalid(format!("cannot serialise report: {e}")))
}
