//! The TillyOS Game Pack for the installation medium. Its own release
//! workflow builds and tests the package, so it is used as published.

use std::fs;
use std::path::Path;

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, read_text, sha256_file};

use crate::shellmate::{GitHubRelease, curl, github, listed_checksum, valid_tag};

const REPOSITORY: &str = "macg4dave/TillyOS_Games";

pub(crate) fn run(args: &[&str]) -> Result<String> {
    let ["download", output] = args else {
        return Err(Error::invalid(
            "Usage: tillyos package games download OUTPUT",
        ));
    };
    let release: GitHubRelease = github(REPOSITORY, "releases/latest")?;
    let file = package_file(&release)?;
    let base = format!(
        "https://github.com/{REPOSITORY}/releases/download/{}",
        release.tag_name
    );
    let work = TempDir::new("tillyos-games-")?;
    let deb = work.path().join(&file);
    let manifest = work.path().join("SHA256SUMS");
    for (name, path) in [(&file[..], &deb), ("SHA256SUMS", &manifest)] {
        curl(&format!("{base}/{name}")).arg("-o").arg(path).run()?;
    }
    ensure(
        listed_checksum(&read_text(&manifest)?, &file) == Some(sha256_file(&deb)?.as_str()),
        || format!("{file} differs from its release manifest"),
    )?;
    let output = Path::new(output);
    fs::create_dir_all(output).at(output)?;
    let destination = output.join(&file);
    fs::copy(&deb, &destination).at(&destination)?;
    Ok(format!("Downloaded {}", destination.display()))
}

/// The ARM64 package of a published stable release.
fn package_file(release: &GitHubRelease) -> Result<String> {
    let tag = &release.tag_name;
    ensure(
        valid_tag(tag) && !release.draft && !release.prerelease,
        || format!("Expected a published stable game pack release, got {tag}"),
    )?;
    Ok(format!(
        "tillyos-games_{}-1_arm64.deb",
        tag.trim_start_matches('v')
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, draft: bool, prerelease: bool) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.into(),
            draft,
            prerelease,
            published_at: String::new(),
        }
    }

    #[test]
    fn only_a_stable_release_goes_on_the_medium() -> Result<()> {
        assert_eq!(
            package_file(&release("v0.9.0", false, false))?,
            "tillyos-games_0.9.0-1_arm64.deb"
        );
        for refused in [
            release("v0.9.0", true, false),
            release("v0.9.0", false, true),
            release("v0.9.0/../x", false, false),
        ] {
            assert!(package_file(&refused).is_err());
        }
        Ok(())
    }

    #[test]
    fn a_file_must_be_listed_exactly_once() {
        let sums = "aa  one.deb\nbb *two.deb\ncc  three.deb\ndd  three.deb\n";
        assert_eq!(listed_checksum(sums, "one.deb"), Some("aa"));
        assert_eq!(listed_checksum(sums, "two.deb"), Some("bb"));
        assert_eq!(listed_checksum(sums, "three.deb"), None);
        assert_eq!(listed_checksum(sums, "missing.deb"), None);
    }
}
