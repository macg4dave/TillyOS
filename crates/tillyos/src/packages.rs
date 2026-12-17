//! The TillyOS Debian packages the installer puts on every installation.
//!
//! Every binary package in `debian/control` is installed by default, with
//! no opt-out: TillyOS always ships its branding and apps. `make packages`
//! builds them into `build/packages`; the installer build checks that each
//! is there exactly once at the version in `debian/changelog`. The packages
//! go into the DVD pool (`dvd::local_packages`); the initrd carries only
//! their names, which the `finish-install.d` hook installs from the medium.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result, ensure};
use crate::fsutil::{self, sha256_file};
use crate::process::Cmd;
use crate::repo::Repo;

/// The initrd file naming the packages, one per line; read by
/// finish-install.d/07tillyos-packages.sh.
pub const NAMES_FILE: &str = "usr/share/tillyos/installer/packages";

/// Debian architectures a package for an ARM64 Chromebook may have.
const ARCHITECTURES: [&str; 2] = ["arm64", "all"];

/// Binary package names in a `debian/control` file, in file order.
pub fn control_packages(control: &str) -> Vec<String> {
    control
        .lines()
        .filter_map(|line| line.strip_prefix("Package:"))
        .map(|name| name.trim().to_owned())
        .collect()
}

/// The version on the first line of `debian/changelog`:
/// `source (version) distribution; urgency=…`.
pub fn changelog_version(changelog: &str) -> Result<String> {
    let first = changelog.lines().next().unwrap_or_default();
    let version = first
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(version, _)| version.trim())
        .filter(|version| !version.is_empty())
        .ok_or_else(|| Error::invalid(format!("debian/changelog: no version in {first:?}")))?;
    Ok(version.to_owned())
}

/// The packages TillyOS ships and their current version.
pub fn expected(repo: &Repo) -> Result<(Vec<String>, String)> {
    let names = control_packages(&fsutil::read_text(&repo.root.join("debian/control"))?);
    ensure(!names.is_empty(), || {
        "debian/control lists no packages".into()
    })?;
    let version = changelog_version(&fsutil::read_text(&repo.root.join("debian/changelog"))?)?;
    Ok((names, version))
}

/// The `.deb` file names `names` at `version` may have, one per architecture.
/// Debian file names leave out an epoch.
fn file_names(name: &str, version: &str) -> Vec<String> {
    ARCHITECTURES
        .iter()
        .map(|arch| file_name(name, version, arch))
        .collect()
}

fn file_name(name: &str, version: &str, arch: &str) -> String {
    let version = version.split_once(':').map_or(version, |(_, rest)| rest);
    format!("{name}_{version}_{arch}.deb")
}

fn check_metadata(path: &Path, file: &str, name: &str, version: &str) -> Result<()> {
    let metadata = Cmd::new("dpkg-deb")
        .args([
            "--show",
            "--showformat=${Package} ${Version} ${Architecture}",
        ])
        .arg(path)
        .text()?;
    let fields: Vec<_> = metadata.split_whitespace().collect();
    ensure(
        matches!(fields.as_slice(), [package, installed_version, arch]
            if *package == name && *installed_version == version && ARCHITECTURES.contains(arch)
                && file_name(package, installed_version, arch) == file),
        || {
            format!(
                "{} has unexpected package metadata: {:?}",
                path.display(),
                metadata.trim()
            )
        },
    )
}

/// For each expected package, the one matching file among `files`.
/// Fails if any package is missing or present more than once.
pub fn select<'a>(names: &[String], version: &str, files: &'a [String]) -> Result<Vec<&'a str>> {
    let mut chosen = Vec::new();
    let mut missing = Vec::new();
    for name in names {
        let candidates = file_names(name, version);
        let found: Vec<&str> = files
            .iter()
            .map(String::as_str)
            .filter(|file| candidates.iter().any(|candidate| candidate == file))
            .collect();
        match found.as_slice() {
            [file] => chosen.push(*file),
            [] => missing.push(candidates.join(" or ")),
            _ => {
                return Err(Error::invalid(format!(
                    "{name} {version} is present more than once: {found:?}"
                )));
            }
        }
    }
    ensure(missing.is_empty(), || {
        format!(
            "TillyOS packages missing (run `make packages`): {}",
            missing.join(", ")
        )
    })?;
    Ok(chosen)
}

/// Fail early, before a long build, if any package is missing or ambiguous.
pub fn check(repo: &Repo) -> Result<()> {
    let (names, version) = expected(repo)?;
    let directory = repo.packages();
    let files = deb_files(&directory)?;
    for (name, file) in names.iter().zip(select(&names, &version, &files)?) {
        check_metadata(&directory.join(file), file, name, &version)?;
    }
    Ok(())
}

/// The checked TillyOS package files in `repo.packages()`, one per package.
pub fn built(repo: &Repo) -> Result<Vec<PathBuf>> {
    let (names, version) = expected(repo)?;
    let directory = repo.packages();
    let files = deb_files(&directory)?;
    let mut paths = Vec::new();
    for (name, file) in names.iter().zip(select(&names, &version, &files)?) {
        let path = directory.join(file);
        check_metadata(&path, file, name, &version)?;
        paths.push(path);
    }
    Ok(paths)
}

/// The `NAMES_FILE` contents for `names`.
pub fn names_file(names: &[String]) -> String {
    names.iter().map(|name| format!("{name}\n")).collect()
}

/// Check the built packages and write their names to `overlay`'s
/// `NAMES_FILE`. Returns file name -> SHA-256 of the files the DVD pool
/// carries, for the build report.
pub fn stage(repo: &Repo, overlay: &Path) -> Result<BTreeMap<String, String>> {
    let (names, version) = expected(repo)?;
    let mut hashes = BTreeMap::new();
    for path in built(repo)? {
        let file = path
            .file_name()
            .ok_or_else(|| Error::invalid("package has no file name"))?
            .to_string_lossy()
            .into_owned();
        hashes.insert(file, sha256_file(&path)?);
    }
    ensure(hashes.len() == names.len(), || {
        format!("expected {} TillyOS packages at {version}", names.len())
    })?;
    fsutil::write(&overlay.join(NAMES_FILE), names_file(&names))?;
    Ok(hashes)
}

/// `name version` of every package in an APT `Packages` index.
pub fn indexed_versions(index: &str) -> Vec<(String, String)> {
    crate::pin::parse_packages(index)
        .into_iter()
        .filter_map(|(name, stanza)| Some((name, stanza.get("Version")?.clone())))
        .collect()
}

/// Every expected package at `version` in the medium's `index`.
pub fn check_indexed(names: &[String], version: &str, index: &str) -> Result<()> {
    let indexed = indexed_versions(index);
    let missing: Vec<&str> = names
        .iter()
        .filter(|name| {
            !indexed
                .iter()
                .any(|(package, indexed)| package == *name && indexed == version)
        })
        .map(String::as_str)
        .collect();
    ensure(missing.is_empty(), || {
        format!(
            "the DVD medium does not offer TillyOS {version} packages: {}",
            missing.join(", ")
        )
    })
}

fn deb_files(dir: &Path) -> Result<Vec<String>> {
    if !dir.is_dir() {
        return Err(Error::invalid(format!(
            "{} does not exist; run `make packages` first",
            dir.display()
        )));
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).at(dir)? {
        let path: PathBuf = entry.at(dir)?.path();
        if let Some(name) = path.file_name().and_then(|name| name.to_str())
            && name.ends_with(".deb")
        {
            files.push(name.to_owned());
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROL: &str = "Source: tillyos\nBuild-Depends: debhelper-compat (= 13)\n\n\
        Package: tillyos-tools\nArchitecture: any\n\n\
        Package: tillyos-branding\nArchitecture: all\n";

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn reads_every_binary_package_and_the_version() -> Result<()> {
        assert_eq!(
            control_packages(CONTROL),
            ["tillyos-tools", "tillyos-branding"]
        );
        assert_eq!(
            changelog_version("tillyos (0.1.0~dev3) unstable; urgency=medium\n\n  * x\n")?,
            "0.1.0~dev3"
        );
        assert!(changelog_version("").is_err());
        assert!(changelog_version("tillyos () unstable\n").is_err());
        Ok(())
    }

    #[test]
    fn selects_one_file_per_package_ignoring_others() -> Result<()> {
        let names = control_packages(CONTROL);
        let files = owned(&[
            "tillyos-branding_0.1.0~dev3_all.deb",
            "tillyos-tools-dbgsym_0.1.0~dev3_arm64.deb",
            "tillyos-tools_0.1.0~dev2_arm64.deb",
            "tillyos-tools_0.1.0~dev3_arm64.deb",
        ]);
        assert_eq!(
            select(&names, "0.1.0~dev3", &files)?,
            [
                "tillyos-tools_0.1.0~dev3_arm64.deb",
                "tillyos-branding_0.1.0~dev3_all.deb"
            ]
        );
        Ok(())
    }

    #[test]
    fn a_missing_wrong_version_or_wrong_arch_package_fails() {
        let names = control_packages(CONTROL);
        let stale = owned(&[
            "tillyos-branding_0.1.0~dev3_all.deb",
            "tillyos-tools_0.1.0~dev2_arm64.deb",
        ]);
        let Err(error) = select(&names, "0.1.0~dev3", &stale) else {
            panic!("stale packages accepted");
        };
        assert!(error.to_string().contains("make packages"), "{error}");
        let x86 = owned(&[
            "tillyos-branding_0.1.0~dev3_all.deb",
            "tillyos-tools_0.1.0~dev3_amd64.deb",
        ]);
        assert!(select(&names, "0.1.0~dev3", &x86).is_err());
    }

    #[test]
    fn a_package_built_for_two_architectures_fails() {
        let names = owned(&["tillyos-tools"]);
        let both = owned(&["tillyos-tools_1_all.deb", "tillyos-tools_1_arm64.deb"]);
        assert!(select(&names, "1", &both).is_err());
    }

    #[test]
    fn the_medium_must_offer_every_package_at_the_version() -> Result<()> {
        let names = control_packages(CONTROL);
        assert_eq!(names_file(&names), "tillyos-tools\ntillyos-branding\n");
        let index = "Package: tillyos-tools\nVersion: 1\nArchitecture: arm64\n\n\
                     Package: tillyos-branding\nVersion: 1\nArchitecture: all\n";
        check_indexed(&names, "1", index)?;
        assert!(check_indexed(&names, "2", index).is_err());
        let partial = "Package: tillyos-tools\nVersion: 1\n";
        assert!(check_indexed(&names, "1", partial).is_err());
        Ok(())
    }

    #[test]
    fn file_names_drop_the_epoch() {
        assert_eq!(
            file_names("tillyos-tools", "1:2.0"),
            ["tillyos-tools_2.0_arm64.deb", "tillyos-tools_2.0_all.deb"]
        );
    }

    #[test]
    fn package_header_must_match_the_filename_and_release_version() -> Result<()> {
        let work = fsutil::TempDir::new("tillyos-package-metadata-")?;
        let source = work.path().join("package");
        let control = source.join("DEBIAN");
        fs::create_dir_all(&control).at(&control)?;
        fsutil::write(
            &control.join("control"),
            "Package: tillyos-tools\nVersion: 1:2.0\nArchitecture: arm64\n\
             Maintainer: TillyOS contributors <noreply@example.com>\nDescription: Test package\n",
        )?;
        let file = "tillyos-tools_2.0_arm64.deb";
        let package = work.path().join(file);
        Cmd::new("dpkg-deb")
            .args(["--build", "--root-owner-group"])
            .arg(&source)
            .arg(&package)
            .run()?;

        check_metadata(&package, file, "tillyos-tools", "1:2.0")?;
        assert!(check_metadata(&package, file, "tillyos-tools", "2.0").is_err());
        assert!(
            check_metadata(
                &package,
                "tillyos-tools_2.0_all.deb",
                "tillyos-tools",
                "1:2.0"
            )
            .is_err()
        );
        assert!(check_metadata(&package, file, "tillyos-settings", "1:2.0").is_err());
        Ok(())
    }
}
