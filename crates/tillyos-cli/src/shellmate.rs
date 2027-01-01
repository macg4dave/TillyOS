use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use serde::Deserialize;
use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, copy_tree, read, read_text, sha256_file, walk, write};
use tillyos::process::Cmd;

#[derive(Deserialize)]
pub(crate) struct GitHubRelease {
    pub(crate) tag_name: String,
    pub(crate) draft: bool,
    pub(crate) prerelease: bool,
    pub(crate) published_at: String,
}

#[derive(Deserialize)]
struct Commit {
    sha: String,
}

struct Release {
    tag: String,
    commit: String,
    upstream: String,
    version: String,
    date: String,
}

pub(crate) fn run(root: &Path, args: &[&str]) -> Result<String> {
    let output = match args {
        ["resolve"] => None,
        ["build", path] => Some(Path::new(path)),
        _ => {
            return Err(Error::invalid(
                "Usage: tillyos package shellmate <resolve | build OUTPUT>",
            ));
        }
    };
    let repository =
        std::env::var("SHELLMATE_REPO").unwrap_or_else(|_| "macg4dave/ShellMate".into());
    ensure(
        repository.split_once('/').is_some_and(|(owner, name)| {
            [owner, name]
                .iter()
                .all(|value| crate::magneton::safe_token(value, b"-_."))
        }),
        || "Invalid ShellMate GitHub repository".into(),
    )?;
    let release = resolve(root, &repository)?;
    if let Some(output) = output {
        build(root, &repository, &release, output)
    } else {
        Ok(format!(
            "tag={}\ncommit={}\nversion={}",
            release.tag, release.commit, release.version
        ))
    }
}

pub(crate) fn curl(url: &str) -> Cmd {
    Cmd::new("curl").args([
        "--disable",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--retry",
        "3",
        url,
    ])
}

pub(crate) fn github<T: serde::de::DeserializeOwned>(
    repository: &str,
    endpoint: &str,
) -> Result<T> {
    let url = format!("https://api.github.com/repos/{repository}/{endpoint}");
    let mut command = curl(&url).args(["--header", "Accept: application/vnd.github+json"]);
    if let Some(token) = std::env::var("GITHUB_TOKEN")
        .ok()
        .filter(|token| crate::magneton::safe_token(token, b"_-"))
    {
        command = command
            .args(["--config", "-"])
            .stdin(format!("header = \"Authorization: Bearer {token}\"\n").into_bytes());
    }
    let body = command.output()?;
    serde_json::from_slice(&body)
        .map_err(|error| Error::invalid(format!("Invalid GitHub response for {endpoint}: {error}")))
}

pub(crate) fn valid_tag(tag: &str) -> bool {
    tag.strip_prefix('v').is_some_and(|version| {
        let segments: Vec<_> = version.split('.').collect();
        segments.len() == 3
            && segments
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

/// The checksum a `sha256sum` manifest gives for `file`, if it lists it once.
pub(crate) fn listed_checksum<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    let mut hashes = sums.lines().filter_map(|line| {
        let (hash, name) = line.split_once("  ").or_else(|| line.split_once(" *"))?;
        (name.trim_start_matches('*') == file).then_some(hash)
    });
    hashes.next().filter(|_| hashes.next().is_none())
}

fn resolve(root: &Path, repository: &str) -> Result<Release> {
    let endpoint = match std::env::var("SHELLMATE_TAG")
        .ok()
        .filter(|value| !value.is_empty())
    {
        Some(tag) if valid_tag(&tag) => format!("releases/tags/{tag}"),
        Some(_) => return Err(Error::invalid("Expected a ShellMate release tag vX.Y.Z")),
        None => "releases/latest".into(),
    };
    let release: GitHubRelease = github(repository, &endpoint)?;
    ensure(
        valid_tag(&release.tag_name) && !release.draft && !release.prerelease,
        || {
            format!(
                "Expected a published stable ShellMate release, got {}",
                release.tag_name
            )
        },
    )?;
    let tag = release.tag_name;
    let commit: Commit = github(repository, &format!("commits/{tag}"))?;
    ensure(
        commit.sha.len() == 40
            && commit
                .sha
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        || format!("Invalid Git commit for {tag}"),
    )?;
    if let Ok(expected) = std::env::var("SHELLMATE_COMMIT") {
        ensure(expected.is_empty() || commit.sha == expected, || {
            format!("{tag} moved from the resolved commit")
        })?;
    }
    let revision: String = read_text(&root.join("shellmate/revision"))?
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    ensure(
        !revision.starts_with('0')
            && !revision.is_empty()
            && revision.bytes().all(|byte| byte.is_ascii_digit()),
        || "Invalid shellmate/revision".into(),
    )?;
    let upstream = tag.trim_start_matches('v').to_owned();
    let version = format!("{upstream}-{revision}");
    let date = Cmd::new("date")
        .args(["-u", "-R", "-d", &release.published_at])
        .env("LC_ALL", "C")
        .text()?;
    Ok(Release {
        tag,
        commit: commit.sha,
        upstream,
        version,
        date: date.trim().into(),
    })
}

fn build(root: &Path, repository: &str, release: &Release, output: &Path) -> Result<String> {
    let work = TempDir::new("tillyos-shellmate-")?;
    let name = format!("shellmate-{}", release.upstream);
    let tarball = format!("{name}.tar.gz");
    let base = format!(
        "https://github.com/{repository}/releases/download/{}",
        release.tag
    );
    let archive = work.path().join(&tarball);
    let manifest = work.path().join("SHA256SUMS");
    for (name, path) in [(&tarball[..], &archive), ("SHA256SUMS", &manifest)] {
        curl(&format!("{base}/{name}")).arg("-o").arg(path).run()?;
    }
    let actual = sha256_file(&archive)?;
    let sums = read_text(&manifest)?;
    ensure(
        listed_checksum(&sums, &tarball) == Some(actual.as_str()),
        || format!("{tarball} differs from its release manifest"),
    )?;
    if let Ok(expected) = std::env::var("SHELLMATE_SHA256") {
        ensure(expected.is_empty() || expected == actual, || {
            format!("{tarball} is not the attested file")
        })?;
    }
    let listing = Cmd::new("tar").arg("-tzf").arg(&archive).text()?;
    let types = Cmd::new("tar").arg("-tzvf").arg(&archive).text()?;
    ensure(
        !listing.is_empty()
            && listing.lines().count() == types.lines().count()
            && listing.lines().all(|path| {
                (path == name || path.starts_with(&format!("{name}/")))
                    && !path.contains('\\')
                    && !path.split('/').any(|part| part == "..")
            })
            && types.lines().all(|line| line.starts_with(['-', 'd'])),
        || format!("Unexpected files in {tarball}"),
    )?;
    Cmd::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(work.path())
        .args(["--no-same-owner", "--no-same-permissions"])
        .run()?;
    let source = work.path().join(name);
    let version = read_text(&source.join("VERSION"))?;
    ensure(version.trim() == release.upstream, || {
        "The release VERSION differs from its tag".into()
    })?;
    let commit = source.join("COMMIT");
    if commit.is_file() {
        ensure(read_text(&commit)?.trim() == release.commit, || {
            "The release COMMIT differs from the tag's commit".into()
        })?;
    }
    for path in [".bash_profile", "profile.d/10-common.sh"] {
        ensure(source.join(path).is_file(), || {
            format!("Release archive is missing {path}")
        })?;
    }
    Cmd::new("bash")
        .args(["-n", "-s"])
        .stdin(read(&source.join(".bash_profile"))?)
        .run()?;
    let modules = source.join("profile.d");
    for file in walk(&modules)?
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "sh"))
    {
        Cmd::new("bash").arg("-n").arg(modules.join(file)).run()?;
    }
    let debian = source.join("debian");
    copy_tree(&root.join("shellmate/debian"), &debian)?;
    for path in walk(&debian)? {
        let path = debian.join(path);
        if path.is_file() {
            let mode = if path == debian.join("rules") {
                0o755
            } else {
                0o644
            };
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).at(&path)?;
        }
    }
    write(
        &debian.join("changelog"),
        format!(
            "shellmate ({}) trixie; urgency=medium\n\n  * ShellMate {}, packaged for TillyOS.\n  * Upstream commit {}.\n\n -- TillyOS contributors <noreply@github.com>  {}\n",
            release.version, release.tag, release.commit, release.date
        ),
    )?;
    Cmd::new("dpkg-buildpackage")
        .args(["-b", "-us", "-uc"])
        .cwd(&source)
        .stream()?;
    fs::create_dir_all(output).at(output)?;
    let file = format!("shellmate_{}_all.deb", release.version);
    let built = work.path().join(&file);
    let destination = output.join(file);
    fs::copy(&built, &destination).at(&built)?;
    Ok(format!("Built {}", destination.display()))
}
