//! Generate `kernel.lock.json` from the archive-signed installer package index.
//!
//! Debian publishes the installer kernel packages (udebs) for backports
//! kernels in `<suite>/main/debian-installer/binary-arm64/Packages.xz`. The
//! suite's `InRelease` is verified with gpgv against Debian's archive keyring;
//! the index must match the hash `InRelease` lists for it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::error::{Error, IoContext, Result, ensure};
use crate::fetch::Fetch;
use crate::fsutil::{TempDir, read_text, sha256_file};
use crate::policy::KERNEL_UDEBS;
use crate::process::Cmd;
use crate::repo::{KernelLock, PinnedUdeb};

pub const ARCHIVE_KEYRING: &str = "/usr/share/keyrings/debian-archive-keyring.gpg";
/// Where TillyOS takes its kernel from (see docs/DEBIAN-INSTALLER.md).
pub const MIRROR: &str = "https://deb.debian.org/debian/";
pub const SUITE: &str = "trixie-backports";
const INDEX: &str = "main/debian-installer/binary-arm64/Packages.xz";

/// Fetch, verify and resolve the udeb set for kernel `abi` in `suite`.
pub fn pin_kernel(base_url: &str, suite: &str, abi: &str, fetch: &dyn Fetch) -> Result<KernelLock> {
    let work = TempDir::new("tillyos-pin-")?;
    let inrelease = work.path().join("InRelease");
    fetch.fetch(&format!("{base_url}dists/{suite}/InRelease"), &inrelease)?;
    let verified = work.path().join("Release");
    Cmd::new("gpgv")
        .args(["--keyring", ARCHIVE_KEYRING, "--output"])
        .arg(&verified)
        .arg(&inrelease)
        .run()?;
    let (sha256, size) = release_entry(&read_text(&verified)?, INDEX)?;
    let index = work.path().join("Packages.xz");
    fetch.fetch(&format!("{base_url}dists/{suite}/{INDEX}"), &index)?;
    ensure(sha256_file(&index)? == sha256, || {
        format!("{INDEX} does not match the signed InRelease")
    })?;
    ensure(
        std::fs::metadata(&index).map(|m| m.len()).ok() == Some(size),
        || format!("{INDEX} size differs from the signed InRelease"),
    )?;
    let packages = Cmd::new("xz").args(["-dc", "--"]).arg(&index).text()?;
    resolve(&parse_packages(&packages), abi, base_url, suite, &sha256)
}

/// `sha256 size` of `path` in a Release file's SHA256 section.
fn release_entry(release: &str, path: &str) -> Result<(String, u64)> {
    let mut in_sha256 = false;
    for line in release.lines() {
        if !line.starts_with(' ') {
            in_sha256 = line.trim_end() == "SHA256:";
            continue;
        }
        if in_sha256 {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if let [hash, size, name] = fields.as_slice() {
                if *name == path {
                    let size = size
                        .parse()
                        .map_err(|_| Error::invalid(format!("bad size for {path} in Release")))?;
                    return Ok(((*hash).to_owned(), size));
                }
            }
        }
    }
    Err(Error::invalid(format!(
        "{path} is not listed in the signed Release"
    )))
}

type Stanza = BTreeMap<String, String>;

/// Package name -> fields, for single-line fields of a Packages file.
fn parse_packages(text: &str) -> BTreeMap<String, Stanza> {
    text.split("\n\n")
        .filter_map(|paragraph| {
            let stanza: Stanza = paragraph
                .lines()
                .filter(|l| !l.starts_with(' '))
                .filter_map(|l| l.split_once(": "))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            Some((stanza.get("Package")?.clone(), stanza))
        })
        .collect()
}

fn resolve(
    packages: &BTreeMap<String, Stanza>,
    abi: &str,
    base_url: &str,
    suite: &str,
    index_sha256: &str,
) -> Result<KernelLock> {
    let suffix = format!("-{abi}-di");
    let mut wanted: Vec<String> = KERNEL_UDEBS
        .iter()
        .map(|b| format!("{b}{suffix}"))
        .collect();
    let mut chosen = BTreeSet::new();
    let mut version = None;
    while let Some(name) = wanted.pop() {
        if !chosen.insert(name.clone()) {
            continue;
        }
        let stanza = packages
            .get(&name)
            .ok_or_else(|| Error::invalid(format!("{name} is not in {suite}")))?;
        let this = stanza.get("Version").cloned().unwrap_or_default();
        match &version {
            None => version = Some(this),
            Some(v) => ensure(*v == this, || {
                format!("{name} has version {this}, expected {v}")
            })?,
        }
        // The name carries the ABI; packages that also declare Kernel-Version
        // (all but linux-base) must declare the same one.
        ensure(
            stanza
                .get("Kernel-Version")
                .map_or(name == format!("linux-base{suffix}"), |declared| {
                    declared == abi
                }),
            || format!("{name} is not built for kernel {abi}"),
        )?;
        // Follow only dependencies on other udebs of this kernel.
        for dep in stanza
            .get("Depends")
            .map(String::as_str)
            .unwrap_or("")
            .split(',')
        {
            let dep = dep.split_whitespace().next().unwrap_or("");
            if dep.ends_with(&suffix) {
                wanted.push(dep.to_owned());
            }
        }
    }
    let mut udebs = Vec::new();
    for name in &chosen {
        let stanza = &packages[name];
        let get = |k: &str| {
            stanza
                .get(k)
                .cloned()
                .ok_or_else(|| Error::invalid(format!("{name} has no {k}")))
        };
        udebs.push(PinnedUdeb {
            package: name.clone(),
            filename: get("Filename")?,
            size: get("Size")?
                .parse()
                .map_err(|_| Error::invalid(format!("{name}: bad Size")))?,
            sha256: get("SHA256")?,
        });
    }
    Ok(KernelLock {
        suite: suite.to_owned(),
        abi: abi.to_owned(),
        version: version.ok_or_else(|| Error::invalid("no kernel udebs selected"))?,
        base_url: base_url.to_owned(),
        index_sha256: index_sha256.to_owned(),
        udebs,
    })
}

/// Download (or reuse) every pinned udeb into `cache`, verifying size and hash.
pub fn fetch_udebs(
    lock: &KernelLock,
    cache: &Path,
    fetch: &dyn Fetch,
) -> Result<Vec<std::path::PathBuf>> {
    std::fs::create_dir_all(cache).map_err(|source| Error::Io {
        path: cache.to_path_buf(),
        source,
    })?;
    let mut paths = Vec::new();
    for udeb in &lock.udebs {
        let path = cache.join(udeb.file_name()?);
        if !path.exists() {
            let partial = path.with_extension("partial");
            let got = fetch
                .fetch(&format!("{}{}", lock.base_url, udeb.filename), &partial)
                .and_then(|()| {
                    ensure(sha256_file(&partial)? == udeb.sha256, || {
                        format!("{} SHA256 mismatch", udeb.package)
                    })
                });
            if let Err(error) = got {
                let _ = std::fs::remove_file(&partial);
                return Err(error);
            }
            std::fs::rename(&partial, &path).map_err(|source| Error::Io {
                path: path.clone(),
                source,
            })?;
        }
        ensure(sha256_file(&path)? == udeb.sha256, || {
            format!(
                "cached {} SHA256 mismatch; preserve and inspect it",
                path.display()
            )
        })?;
        ensure(
            std::fs::metadata(&path).at(&path)?.len() == udeb.size,
            || format!("{} size differs from the kernel pin", path.display()),
        )?;
        paths.push(path);
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = "Origin: Debian\nSHA256:\n aaaa 10 main/binary-arm64/Packages.xz\n \
                           bbbb 20 main/debian-installer/binary-arm64/Packages.xz\nAcquire-By-Hash: yes\n";

    #[test]
    fn cached_udeb_size_and_hash_must_match() -> Result<()> {
        struct NoNetwork;
        impl Fetch for NoNetwork {
            fn fetch(&self, _: &str, _: &Path) -> Result<()> {
                Err(Error::invalid("unexpected download"))
            }
        }
        let dir = TempDir::new("tillyos-udeb-cache-")?;
        let file = dir.path().join("kernel.udeb");
        crate::fsutil::write(&file, b"fixture")?;
        let mut lock = resolve(
            &parse_packages(&index("9.9", None)),
            "9.9",
            "https://m/",
            "s",
            "h",
        )?;
        lock.udebs = vec![PinnedUdeb {
            package: "kernel".into(),
            filename: "pool/kernel.udeb".into(),
            size: 7,
            sha256: sha256_file(&file)?,
        }];
        assert_eq!(fetch_udebs(&lock, dir.path(), &NoNetwork)?, [file.clone()]);
        lock.udebs[0].size = 8;
        assert!(fetch_udebs(&lock, dir.path(), &NoNetwork).is_err());
        lock.udebs[0].size = 7;
        crate::fsutil::write(&file, b"corrupt")?;
        assert!(fetch_udebs(&lock, dir.path(), &NoNetwork).is_err());
        Ok(())
    }

    #[test]
    fn release_entry_reads_only_the_sha256_section() -> Result<()> {
        assert_eq!(release_entry(RELEASE, INDEX)?, ("bbbb".into(), 20));
        assert!(release_entry(RELEASE, "main/other").is_err());
        let md5_only = "MD5Sum:\n bbbb 20 main/debian-installer/binary-arm64/Packages.xz\n";
        assert!(release_entry(md5_only, INDEX).is_err());
        Ok(())
    }

    fn stanza(name: &str, depends: &str, abi: &str) -> String {
        format!(
            "Package: {name}\nVersion: 1-1\nKernel-Version: {abi}\nDepends: {depends}\n\
             Filename: pool/{name}.udeb\nSize: 3\nSHA256: {}\n",
            "0".repeat(64)
        )
    }

    fn index(abi: &str, skip: Option<&str>) -> String {
        let s = |b: &str| format!("{b}-{abi}-di");
        let mut text = String::new();
        for base in KERNEL_UDEBS
            .iter()
            .chain(["base-modules", "linux-base"].iter())
        {
            if Some(*base) == skip {
                continue;
            }
            let depends = match *base {
                "linux-base" => String::new(),
                "linux-binary" => s("linux-base"),
                "base-modules" => format!("{}, {}", s("linux-base"), s("linux-binary")),
                _ => format!("{}, {}, busybox-udeb", s("base-modules"), s("linux-binary")),
            };
            text += &stanza(&s(base), &depends, abi);
            text.push('\n');
        }
        text
    }

    #[test]
    fn resolves_the_module_set_with_dependencies() -> Result<()> {
        let lock = resolve(
            &parse_packages(&index("9.9+deb13-arm64", None)),
            "9.9+deb13-arm64",
            "https://m/",
            "s",
            "h",
        )?;
        let names: Vec<_> = lock.udebs.iter().map(|u| u.package.as_str()).collect();
        assert_eq!(names.len(), KERNEL_UDEBS.len() + 2);
        assert!(names.contains(&"base-modules-9.9+deb13-arm64-di"));
        assert!(names.contains(&"linux-base-9.9+deb13-arm64-di"));
        assert!(
            !names.iter().any(|n| n.starts_with("busybox")),
            "non-kernel dependency pinned"
        );
        assert_eq!(lock.version, "1-1");
        Ok(())
    }

    #[test]
    fn linux_base_without_kernel_version_is_resolved() -> Result<()> {
        let abi = "9.9+deb13-arm64";
        let mut packages = parse_packages(&index(abi, None));
        packages
            .get_mut(&format!("linux-base-{abi}-di"))
            .ok_or_else(|| Error::invalid("fixture lacks linux-base"))?
            .remove("Kernel-Version");
        let lock = resolve(&packages, abi, "https://m/", "s", "h")?;
        assert_eq!(lock.udebs.len(), KERNEL_UDEBS.len() + 2);
        Ok(())
    }

    #[test]
    fn missing_or_wrong_kernel_udebs_fail() {
        let abi = "9.9+deb13-arm64";
        let missing = parse_packages(&index(abi, Some("mmc-modules")));
        assert!(resolve(&missing, abi, "https://m/", "s", "h").is_err());
        let other =
            parse_packages(&index(abi, None).replace("Kernel-Version: 9.9", "Kernel-Version: 9.8"));
        assert!(resolve(&other, abi, "https://m/", "s", "h").is_err());
        let mut undeclared = parse_packages(&index(abi, None));
        if let Some(stanza) = undeclared.get_mut(&format!("mmc-modules-{abi}-di")) {
            stanza.remove("Kernel-Version");
        }
        assert!(resolve(&undeclared, abi, "https://m/", "s", "h").is_err());
    }
}
