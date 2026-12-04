//! Pinned inputs: the official Debian Installer image and firmware package.
//! Nothing is published unless every pin matches; mismatched existing files
//! are kept for inspection, never overwritten.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{IoContext, Result, ensure};
use crate::fetch::{self, Fetch};
use crate::fsutil::{TempDir, path_occupied, publish_directory, sha256_file, write};
use crate::process::Cmd;
use crate::repo::{InstallerLock, PackageLock, Repo, to_json};

pub const INSTALLER_RAW: &str = "debian-installer.img";
const INSTALLER_GZ: &str = "debian-installer.img.gz";
const UPSTREAM_SUMS: &str = "upstream-SHA256SUMS";

/// Return the verified official installer directory, downloading it if absent.
pub fn installer(repo: &Repo, fetch: &dyn Fetch) -> Result<PathBuf> {
    let lock = repo.installer_lock()?;
    let output = repo.downloads();
    let destination = output.join(cache_name(&lock)?);
    if path_occupied(&destination)? {
        verify_installer_cache(&destination, &lock)?;
        return Ok(destination);
    }
    let staging = TempDir::new_in(&output, ".debian-installer-")?;
    let pending = staging.path().join("complete");
    fs::create_dir(&pending).at(&pending)?;
    let upstream_sums = pending.join(UPSTREAM_SUMS);
    fetch.fetch(&format!("{}SHA256SUMS", lock.base_url), &upstream_sums)?;
    verify_upstream_sums(&upstream_sums, &lock)?;
    let compressed = pending.join(INSTALLER_GZ);
    fetch.fetch(&format!("{}{}", lock.base_url, lock.image), &compressed)?;
    ensure(sha256_file(&compressed)? == lock.compressed_sha256, || {
        "pinned Debian Installer image SHA256 mismatch".into()
    })?;
    let raw = pending.join(INSTALLER_RAW);
    Cmd::new("gzip")
        .args(["-dc", "--"])
        .arg(&compressed)
        .stdout_to(&raw)?;
    ensure(raw_image_matches(&raw, &lock)?, || {
        "pinned Debian Installer raw size/SHA256 mismatch".into()
    })?;
    write(
        &pending.join("SHA256SUMS"),
        format!(
            "{}  {INSTALLER_GZ}\n{}  {INSTALLER_RAW}\n",
            lock.compressed_sha256, lock.raw_sha256
        ),
    )?;
    write(&pending.join("installer-source.json"), to_json(&lock)?)?;
    write(
        &pending.join("build-report.txt"),
        format!(
            "Official Debian Installer {}\nUnmodified upstream Depthcharge image {}; SHA256 verified.\n\
             NOT VALIDATED: Magneton boot, audio safety, installation, updates or recovery.\n",
            lock.version, lock.image
        ),
    )?;
    if let Err(error) = publish_directory(&pending, &destination) {
        if !path_occupied(&destination)? {
            return Err(error);
        }
        verify_installer_cache(&destination, &lock)?;
    }
    Ok(destination)
}

/// One directory per pinned image: a release publishes several images.
fn cache_name(lock: &InstallerLock) -> Result<String> {
    let id = lock
        .raw_sha256
        .get(..12)
        .filter(|id| id.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| crate::error::Error::invalid("invalid pinned installer raw_sha256"))?;
    Ok(format!("debian-installer-{}-{id}", lock.version))
}

fn verify_installer_cache(directory: &Path, lock: &InstallerLock) -> Result<()> {
    verify_upstream_sums(&directory.join(UPSTREAM_SUMS), lock)?;
    // Recheck image size and hashes independently of the cached manifest.
    let matches = raw_image_matches(&directory.join(INSTALLER_RAW), lock)?
        && sha256_file(&directory.join(INSTALLER_GZ))? == lock.compressed_sha256;
    ensure(matches, || {
        format!(
            "existing Debian Installer in {} differs from the pinned image size or hashes; preserve and inspect it",
            directory.display()
        )
    })
}

fn verify_upstream_sums(path: &Path, lock: &InstallerLock) -> Result<()> {
    ensure(sha256_file(path)? == lock.checksums_sha256, || {
        format!(
            "pinned Debian Installer checksum record mismatch: {}",
            path.display()
        )
    })
}

fn raw_image_matches(raw: &Path, lock: &InstallerLock) -> Result<bool> {
    Ok(fs::metadata(raw).at(raw)?.len() == lock.raw_size && sha256_file(raw)? == lock.raw_sha256)
}

/// Return the verified pinned package from `cache`, downloading it if absent.
pub fn package(cache: &Path, lock: &PackageLock, fetch: &dyn Fetch) -> Result<PathBuf> {
    fetch::cached(
        cache,
        lock.file_name()?,
        &lock.url,
        &lock.sha256,
        None,
        fetch,
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::fsutil::{read, sha256_bytes};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Barrier;
    use std::thread;

    /// Serves fixed bodies by URL suffix; records calls; never uses the network.
    struct Fake {
        bodies: HashMap<&'static str, Vec<u8>>,
        calls: RefCell<Vec<String>>,
        offline: bool,
    }

    impl Fetch for Fake {
        fn fetch(&self, url: &str, destination: &Path) -> Result<()> {
            self.calls.borrow_mut().push(url.to_owned());
            crate::fetch::require_https(url)?;
            if self.offline {
                return Err(Error::invalid("offline"));
            }
            let body = self
                .bodies
                .iter()
                .find(|(suffix, _)| url.ends_with(*suffix))
                .map(|(_, body)| body.clone())
                .ok_or_else(|| Error::invalid(format!("unexpected URL {url}")))?;
            write(destination, body)
        }
    }

    fn gzip(data: &[u8]) -> Result<Vec<u8>> {
        Cmd::new("gzip")
            .args(["-c", "-n"])
            .stdin(data.to_vec())
            .output()
    }

    struct Fixture {
        repo: Repo,
        _dir: TempDir,
        fake: Fake,
        raw: Vec<u8>,
        lock: serde_json::Value,
    }

    fn fixture() -> Result<Fixture> {
        let dir = TempDir::new("tillyos-acquire-")?;
        let raw = b"fixture installer image".to_vec();
        let compressed = gzip(&raw)?;
        let sums = b"upstream checksum fixture".to_vec();
        let lock = serde_json::json!({
            "version": "fixture", "base_url": "https://example.invalid/", "image": "netboot/image.gz",
            "checksums_sha256": sha256_bytes(&sums), "compressed_sha256": sha256_bytes(&compressed),
            "raw_sha256": sha256_bytes(&raw), "raw_size": raw.len(),
        });
        let repo = Repo::new(dir.path());
        let fixture = Fixture {
            fake: Fake {
                bodies: HashMap::from([("SHA256SUMS", sums), ("image.gz", compressed)]),
                calls: RefCell::new(Vec::new()),
                offline: false,
            },
            repo,
            _dir: dir,
            raw,
            lock,
        };
        fixture.write_lock()?;
        Ok(fixture)
    }

    impl Fixture {
        fn write_lock(&self) -> Result<()> {
            let dir = self.repo.root.join("systems/chromebook_corsola");
            fs::create_dir_all(&dir).at(&dir)?;
            write(&dir.join("installer.lock.json"), self.lock.to_string())
        }
        fn published(&self) -> PathBuf {
            let id = self.lock["raw_sha256"].as_str().unwrap_or_default();
            let id = id.get(..12).unwrap_or_default();
            self.repo
                .downloads()
                .join(format!("debian-installer-fixture-{id}"))
        }
    }

    #[test]
    fn verified_image_is_published_and_reused_without_network() -> Result<()> {
        let mut f = fixture()?;
        let result = installer(&f.repo, &f.fake)?;
        assert_eq!(read(&result.join(INSTALLER_RAW))?, f.raw);
        f.fake.offline = true;
        assert_eq!(installer(&f.repo, &f.fake)?, result);
        assert_eq!(f.fake.calls.borrow().len(), 2, "reuse must not download");
        write(&result.join(INSTALLER_RAW), b"corrupt")?;
        let error = installer(&f.repo, &f.fake)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("existing Debian Installer"), "{error}");
        assert_eq!(read(&result.join(INSTALLER_RAW))?, b"corrupt");
        Ok(())
    }

    #[test]
    fn concurrent_installers_reuse_the_first_verified_publication() -> Result<()> {
        struct ParallelDownload<'a> {
            bodies: &'a HashMap<&'static str, Vec<u8>>,
            started: Barrier,
        }
        impl Fetch for ParallelDownload<'_> {
            fn fetch(&self, url: &str, path: &Path) -> Result<()> {
                self.started.wait();
                let (_, data) = self
                    .bodies
                    .iter()
                    .find(|(suffix, _)| url.ends_with(*suffix))
                    .ok_or_else(|| Error::invalid(format!("unexpected URL {url}")))?;
                write(path, data)
            }
        }
        let f = fixture()?;
        let repo = &f.repo;
        let download = ParallelDownload {
            bodies: &f.fake.bodies,
            started: Barrier::new(2),
        };
        thread::scope(|scope| {
            let first = scope.spawn(|| installer(repo, &download));
            let second = installer(repo, &download);
            let first = first
                .join()
                .map_err(|_| Error::invalid("installer download thread panicked"))??;
            assert_eq!(first, second?);
            assert_eq!(read(&first.join(INSTALLER_RAW))?, f.raw);
            Ok(())
        })
    }

    #[test]
    fn cached_installer_must_match_the_raw_size_pin() -> Result<()> {
        let mut f = fixture()?;
        let cached = installer(&f.repo, &f.fake)?;
        f.lock["raw_size"] = serde_json::json!(1);
        f.write_lock()?;
        f.fake.offline = true;
        let error = installer(&f.repo, &f.fake)
            .err()
            .ok_or_else(|| Error::invalid("cached installer with a wrong size pin accepted"))?;
        assert!(error.to_string().contains("existing Debian Installer"));
        assert_eq!(f.fake.calls.borrow().len(), 2);
        assert_eq!(read(&cached.join(INSTALLER_RAW))?, f.raw);
        Ok(())
    }

    #[test]
    fn broken_cache_links_are_preserved_without_downloading() -> Result<()> {
        let f = fixture()?;
        let cache = f.repo.downloads();
        fs::create_dir_all(&cache).at(&cache)?;
        let missing = Path::new("missing");
        let installer_link = f.published();
        let firmware_link = cache.join("fw.deb");
        for link in [&installer_link, &firmware_link] {
            std::os::unix::fs::symlink(missing, link).at(link)?;
        }
        assert!(installer(&f.repo, &f.fake).is_err());
        let lock = firmware_lock("https://example.test/fw.deb", &"0".repeat(64));
        assert!(package(&cache, &lock, &f.fake).is_err());
        assert!(f.fake.calls.borrow().is_empty());
        assert_eq!(fs::read_link(&installer_link).at(&installer_link)?, missing);
        assert_eq!(fs::read_link(&firmware_link).at(&firmware_link)?, missing);
        Ok(())
    }

    #[test]
    fn each_pinned_image_has_its_own_cache_directory() -> Result<()> {
        let mut f = fixture()?;
        let first = installer(&f.repo, &f.fake)?;
        assert_eq!(first, f.published());
        // Another image of the same release (the text and graphical media share
        // a version) must not be checked against, or replace, the cached one.
        let other = b"another installer image".to_vec();
        let compressed = gzip(&other)?;
        f.lock["compressed_sha256"] = serde_json::json!(sha256_bytes(&compressed));
        f.lock["raw_sha256"] = serde_json::json!(sha256_bytes(&other));
        f.lock["raw_size"] = serde_json::json!(other.len());
        f.fake.bodies.insert("image.gz", compressed);
        f.write_lock()?;
        let second = installer(&f.repo, &f.fake)?;
        assert_ne!(first, second);
        assert_eq!(read(&second.join(INSTALLER_RAW))?, other);
        assert_eq!(read(&first.join(INSTALLER_RAW))?, f.raw);
        f.lock["raw_sha256"] = serde_json::json!("not-a-hash");
        f.write_lock()?;
        assert!(installer(&f.repo, &f.fake).is_err());
        Ok(())
    }

    #[test]
    fn corrupted_upstream_checksum_record_prevents_cache_reuse() -> Result<()> {
        let f = fixture()?;
        let cached = installer(&f.repo, &f.fake)?;
        let sums = cached.join(UPSTREAM_SUMS);
        write(&sums, b"corrupted provenance")?;
        let error = installer(&f.repo, &f.fake)
            .err()
            .ok_or_else(|| Error::invalid("corrupted checksum record was accepted"))?;
        assert!(error.to_string().contains(UPSTREAM_SUMS));
        assert_eq!(f.fake.calls.borrow().len(), 2);
        assert_eq!(read(&sums)?, b"corrupted provenance");
        Ok(())
    }

    #[test]
    fn wrong_pins_publish_nothing() -> Result<()> {
        for field in [
            "checksums_sha256",
            "compressed_sha256",
            "raw_sha256",
            "raw_size",
        ] {
            let mut f = fixture()?;
            f.lock[field] = if field == "raw_size" {
                serde_json::json!(1)
            } else {
                serde_json::json!("0".repeat(64))
            };
            f.write_lock()?;
            assert!(installer(&f.repo, &f.fake).is_err(), "{field} accepted");
            assert!(!f.published().exists(), "{field} published");
        }
        Ok(())
    }

    #[test]
    fn network_failure_and_insecure_url_publish_nothing() -> Result<()> {
        let mut f = fixture()?;
        f.fake.offline = true;
        assert!(installer(&f.repo, &f.fake).is_err());
        assert!(!f.published().exists());
        f.fake.offline = false;
        f.lock["base_url"] = serde_json::json!("http://example.invalid/");
        f.write_lock()?;
        let error = installer(&f.repo, &f.fake)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("non-HTTPS"), "{error}");
        assert!(!f.published().exists());
        Ok(())
    }

    fn firmware_lock(url: &str, sha256: &str) -> PackageLock {
        PackageLock {
            package: "firmware-mediatek".into(),
            version: "fixture".into(),
            url: url.into(),
            sha256: sha256.into(),
        }
    }

    #[test]
    fn concurrent_firmware_downloads_share_only_verified_output() -> Result<()> {
        struct ParallelDownload(Barrier);

        impl Fetch for ParallelDownload {
            fn fetch(&self, _url: &str, destination: &Path) -> Result<()> {
                use std::io::Write;
                self.0.wait();
                let result = fs::File::create_new(destination)
                    .and_then(|mut file| file.write_all(b"verified fixture"))
                    .at(destination);
                self.0.wait();
                result
            }
        }

        let dir = TempDir::new("tillyos-firmware-parallel-")?;
        let lock = firmware_lock(
            "https://example.test/fw.deb",
            &sha256_bytes(b"verified fixture"),
        );
        let fetch = ParallelDownload(Barrier::new(2));
        thread::scope(|scope| {
            let first = scope.spawn(|| package(dir.path(), &lock, &fetch));
            let second = package(dir.path(), &lock, &fetch);
            let first = first
                .join()
                .map_err(|_| Error::invalid("download thread panicked"))??;
            assert_eq!(first, second?);
            assert_eq!(read(&first)?, b"verified fixture");
            assert_eq!(fs::read_dir(dir.path()).at(dir.path())?.count(), 1);
            Ok(())
        })
    }

    #[test]
    fn firmware_reuses_verified_cache_and_rejects_corrupt_cache() -> Result<()> {
        let dir = TempDir::new("tillyos-firmware-")?;
        let cached = dir.path().join("fw.deb");
        write(&cached, b"verified fixture")?;
        let offline = Fake {
            bodies: HashMap::new(),
            calls: RefCell::new(Vec::new()),
            offline: true,
        };
        let lock = firmware_lock(
            "https://example.test/fw.deb",
            &sha256_bytes(b"verified fixture"),
        );
        assert_eq!(package(dir.path(), &lock, &offline)?, cached);
        let wrong = firmware_lock("https://example.test/fw.deb", &"0".repeat(64));
        assert!(package(dir.path(), &wrong, &offline).is_err());
        assert_eq!(
            read(&cached)?,
            b"verified fixture",
            "corrupt cache overwritten"
        );
        assert!(offline.calls.borrow().is_empty());
        Ok(())
    }

    #[test]
    fn firmware_failures_publish_nothing() -> Result<()> {
        let lock = firmware_lock("https://example.test/fw.deb", &"0".repeat(64));
        for offline in [true, false] {
            let dir = TempDir::new("tillyos-firmware-")?;
            let fake = Fake {
                bodies: HashMap::from([("fw.deb", b"wrong contents".to_vec())]),
                calls: RefCell::new(Vec::new()),
                offline,
            };
            assert!(package(dir.path(), &lock, &fake).is_err());
            assert!(!dir.path().join("fw.deb").exists());
            assert!(fs::read_dir(dir.path()).at(dir.path())?.next().is_none());
        }
        let dir = TempDir::new("tillyos-firmware-")?;
        let insecure = firmware_lock("http://example.test/fw.deb", &"0".repeat(64));
        let fake = Fake {
            bodies: HashMap::new(),
            calls: RefCell::new(Vec::new()),
            offline: false,
        };
        assert!(package(dir.path(), &insecure, &fake).is_err());
        Ok(())
    }
}
