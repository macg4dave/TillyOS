//! Generate `kernel.lock.json` from the archive-signed installer package index.
//!
//! Debian publishes the installer kernel packages (udebs) for backports
//! kernels in `<suite>/main/debian-installer/binary-arm64/Packages.xz`. The
//! suite's `InRelease` is verified with gpgv against Debian's archive keyring;
//! the index must match the hash `InRelease` lists for it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result, ensure};
use crate::fetch::Fetch;
use crate::fsutil::{TempDir, read_text, sha256_file};
use crate::policy::{KERNEL_MODULES_PACKAGE, KERNEL_UDEBS};
use crate::process::Cmd;
use crate::repo::{KernelLock, PinnedDeb, PinnedUdeb};

pub const ARCHIVE_KEYRING: &str = "/usr/share/keyrings/debian-archive-keyring.gpg";
/// Where TillyOS takes its kernel from (see docs/DEBIAN-INSTALLER.md).
pub const MIRROR: &str = "https://deb.debian.org/debian/";
pub const SUITE: &str = "trixie-backports";
const INDEX: &str = "main/debian-installer/binary-arm64/Packages.xz";
const MAIN_INDEX: &str = "main/binary-arm64/Packages.xz";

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
    let release = read_text(&verified)?;
    let (index_sha256, installer) =
        signed_index(&release, base_url, suite, INDEX, work.path(), fetch)?;
    let (version, udebs) = resolve(&installer, abi, suite)?;
    let (main_sha256, main) =
        signed_index(&release, base_url, suite, MAIN_INDEX, work.path(), fetch)?;
    let modules_package = resolve_modules_package(&main, abi, &version, &main_sha256)?;
    Ok(KernelLock {
        suite: suite.to_owned(),
        abi: abi.to_owned(),
        version,
        base_url: base_url.to_owned(),
        index_sha256,
        udebs,
        modules_package,
    })
}

/// Download `path` of `suite`, check it against the verified Release and
/// return its SHA-256 and parsed stanzas.
fn signed_index(
    release: &str,
    base_url: &str,
    suite: &str,
    path: &str,
    work: &Path,
    fetch: &dyn Fetch,
) -> Result<(String, BTreeMap<String, Stanza>)> {
    let (sha256, size) = release_entry(release, path)?;
    let index = work.join(path.replace('/', "_"));
    fetch.fetch(&format!("{base_url}dists/{suite}/{path}"), &index)?;
    ensure(sha256_file(&index)? == sha256, || {
        format!("{path} does not match the signed InRelease")
    })?;
    ensure(
        std::fs::metadata(&index).map(|m| m.len()).ok() == Some(size),
        || format!("{path} size differs from the signed InRelease"),
    )?;
    let packages = Cmd::new("xz").args(["-dc", "--"]).arg(&index).text()?;
    Ok((sha256, parse_packages(&packages)))
}

/// Debian's full module package for `abi`, which must have the udebs' version.
fn resolve_modules_package(
    packages: &BTreeMap<String, Stanza>,
    abi: &str,
    version: &str,
    index_sha256: &str,
) -> Result<PinnedDeb> {
    let name = format!("{KERNEL_MODULES_PACKAGE}-{abi}");
    let stanza = packages
        .get(&name)
        .ok_or_else(|| Error::invalid(format!("{name} is not in {MAIN_INDEX}")))?;
    let get = |k: &str| {
        stanza
            .get(k)
            .cloned()
            .ok_or_else(|| Error::invalid(format!("{name} has no {k}")))
    };
    ensure(get("Version")? == version, || {
        format!("{name} version differs from the kernel udebs ({version})")
    })?;
    let package = PinnedDeb {
        package: name.clone(),
        version: version.to_owned(),
        filename: get("Filename")?,
        size: get("Size")?
            .parse()
            .map_err(|_| Error::invalid(format!("{name}: bad Size")))?,
        sha256: get("SHA256")?,
        index_sha256: index_sha256.to_owned(),
    };
    package.file_name()?;
    Ok(package)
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

/// The kernel udeb set for `abi` and its single package version.
fn resolve(
    packages: &BTreeMap<String, Stanza>,
    abi: &str,
    suite: &str,
) -> Result<(String, Vec<PinnedUdeb>)> {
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
    let version = version.ok_or_else(|| Error::invalid("no kernel udebs selected"))?;
    Ok((version, udebs))
}

/// Download (or reuse) every pinned udeb into `cache`, verifying size and hash.
pub fn fetch_udebs(lock: &KernelLock, cache: &Path, fetch: &dyn Fetch) -> Result<Vec<PathBuf>> {
    lock.udebs
        .iter()
        .map(|udeb| {
            fetch_pinned(
                &lock.base_url,
                &udeb.filename,
                udeb.file_name()?,
                udeb.size,
                &udeb.sha256,
                cache,
                fetch,
            )
        })
        .collect()
}

/// Download (or reuse) the pinned full module package into `cache`.
pub fn fetch_modules_package(
    lock: &KernelLock,
    cache: &Path,
    fetch: &dyn Fetch,
) -> Result<PathBuf> {
    let package = &lock.modules_package;
    fetch_pinned(
        &lock.base_url,
        &package.filename,
        package.file_name()?,
        package.size,
        &package.sha256,
        cache,
        fetch,
    )
}

/// One pinned pool file: published in `cache` only after its hash matched;
/// an existing file is rechecked, never replaced.
fn fetch_pinned(
    base_url: &str,
    filename: &str,
    file_name: &str,
    size: u64,
    sha256: &str,
    cache: &Path,
    fetch: &dyn Fetch,
) -> Result<PathBuf> {
    std::fs::create_dir_all(cache).at(cache)?;
    let path = cache.join(file_name);
    if !path.exists() {
        let partial = path.with_extension("partial");
        let got = fetch
            .fetch(&format!("{base_url}{filename}"), &partial)
            .and_then(|()| {
                ensure(sha256_file(&partial)? == sha256, || {
                    format!("{file_name} SHA256 mismatch")
                })
            });
        if let Err(error) = got {
            let _ = std::fs::remove_file(&partial);
            return Err(error);
        }
        std::fs::rename(&partial, &path).at(&path)?;
    }
    ensure(sha256_file(&path)? == sha256, || {
        format!(
            "cached {} SHA256 mismatch; preserve and inspect it",
            path.display()
        )
    })?;
    ensure(std::fs::metadata(&path).at(&path)?.len() == size, || {
        format!("{} size differs from the kernel pin", path.display())
    })?;
    Ok(path)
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
        let package = dir.path().join("linux-modules.deb");
        crate::fsutil::write(&package, b"modules")?;
        let mut lock = KernelLock {
            suite: "s".into(),
            abi: "9.9".into(),
            version: "1-1".into(),
            base_url: "https://m/".into(),
            index_sha256: "h".into(),
            udebs: vec![PinnedUdeb {
                package: "kernel".into(),
                filename: "pool/kernel.udeb".into(),
                size: 7,
                sha256: sha256_file(&file)?,
            }],
            modules_package: PinnedDeb {
                package: "linux-modules-9.9".into(),
                version: "1-1".into(),
                filename: "pool/linux-modules.deb".into(),
                size: 7,
                sha256: sha256_file(&package)?,
                index_sha256: "m".into(),
            },
        };
        assert_eq!(fetch_udebs(&lock, dir.path(), &NoNetwork)?, [file.clone()]);
        assert_eq!(
            fetch_modules_package(&lock, dir.path(), &NoNetwork)?,
            package
        );
        lock.udebs[0].size = 8;
        assert!(fetch_udebs(&lock, dir.path(), &NoNetwork).is_err());
        lock.udebs[0].size = 7;
        crate::fsutil::write(&file, b"corrupt")?;
        assert!(fetch_udebs(&lock, dir.path(), &NoNetwork).is_err());
        crate::fsutil::write(&package, b"corrupt")?;
        assert!(fetch_modules_package(&lock, dir.path(), &NoNetwork).is_err());
        Ok(())
    }

    fn main_index(name: &str, version: &str, filename: &str) -> BTreeMap<String, Stanza> {
        parse_packages(&format!(
            "Package: {name}\nVersion: {version}\nFilename: {filename}\nSize: 86\nSHA256: {}\n",
            "a".repeat(64)
        ))
    }

    #[test]
    fn modules_package_must_match_the_kernel_udebs() -> Result<()> {
        let abi = "9.9+deb13-arm64";
        let pool = "pool/main/l/linux/linux-modules-9.9+deb13-arm64_1-1_arm64.deb";
        let good = main_index("linux-modules-9.9+deb13-arm64", "1-1", pool);
        let package = resolve_modules_package(&good, abi, "1-1", "idx")?;
        assert_eq!((package.size, package.index_sha256.as_str()), (86, "idx"));
        assert!(resolve_modules_package(&good, abi, "1-2", "idx").is_err());
        assert!(resolve_modules_package(&good, "9.8+deb13-arm64", "1-1", "idx").is_err());
        let escaped = main_index("linux-modules-9.9+deb13-arm64", "1-1", "pool/../x.deb");
        assert!(resolve_modules_package(&escaped, abi, "1-1", "idx").is_err());
        let udeb = main_index("linux-modules-9.9+deb13-arm64", "1-1", "pool/x.udeb");
        assert!(resolve_modules_package(&udeb, abi, "1-1", "idx").is_err());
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
        let (version, udebs) = resolve(
            &parse_packages(&index("9.9+deb13-arm64", None)),
            "9.9+deb13-arm64",
            "s",
        )?;
        let names: Vec<_> = udebs.iter().map(|u| u.package.as_str()).collect();
        assert_eq!(names.len(), KERNEL_UDEBS.len() + 2);
        assert!(names.contains(&"base-modules-9.9+deb13-arm64-di"));
        assert!(names.contains(&"linux-base-9.9+deb13-arm64-di"));
        assert!(
            !names.iter().any(|n| n.starts_with("busybox")),
            "non-kernel dependency pinned"
        );
        assert_eq!(version, "1-1");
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
        let (_, udebs) = resolve(&packages, abi, "s")?;
        assert_eq!(udebs.len(), KERNEL_UDEBS.len() + 2);
        Ok(())
    }

    #[test]
    fn missing_or_wrong_kernel_udebs_fail() {
        let abi = "9.9+deb13-arm64";
        let missing = parse_packages(&index(abi, Some("mmc-modules")));
        assert!(resolve(&missing, abi, "s").is_err());
        let other =
            parse_packages(&index(abi, None).replace("Kernel-Version: 9.9", "Kernel-Version: 9.8"));
        assert!(resolve(&other, abi, "s").is_err());
        let mut undeclared = parse_packages(&index(abi, None));
        if let Some(stanza) = undeclared.get_mut(&format!("mmc-modules-{abi}-di")) {
            stanza.remove("Kernel-Version");
        }
        assert!(resolve(&undeclared, abi, "s").is_err());
    }
}
