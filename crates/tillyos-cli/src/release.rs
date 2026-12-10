//! `tillyos release X.Y.Z`: build a TillyOS release image locally and
//! publish it as a GitHub release (docs/RELEASING.md has the checklist).
//!
//! The release is built from a fresh clone of the commit HEAD names, never
//! from the working tree, so uncommitted edits cannot reach a release.
//! Pinned downloads (build/downloads) and Cargo's registry are shared with
//! the checkout; the compilation and the packages are the clone's own.
//! Needs git, Docker and gh (logged in, with push rights).

use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{self, sha256_file};
use tillyos::process::Cmd;

use crate::docker::{self, Docker, Progress};
use crate::images;
use crate::test_image::IMAGE;

pub(crate) const HELP: &str = "\
Usage:
  tillyos release <X.Y.Z> [--dry-run]
      Build the installer image from a clean clone of HEAD and publish it as
      GitHub release vX.Y.Z (asks first). --dry-run builds and prepares the
      files in build/release/vX.Y.Z only. A 0.Y.Z version is a beta: the
      image keeps the TILLYOSLOG diagnostic log volume and is published as a
      GitHub pre-release. See docs/RELEASING.md.
  tillyos release check <X.Y.Z>
      Check that the release notes in CHANGELOG.md are
      ready for release X.Y.Z, and print the build settings for it as
      KEY=value lines (BETA, DEBUGVOL, TITLE). Used by the release workflow.
  tillyos release prepare <X.Y.Z> <built-image-dir> <out-dir> <commit>
      Turn an installer build into the release files (renamed image, split
      under GitHub's 2 GiB limit, SHA256SUMS, build report, pinned sources)
      in <out-dir>/assets and the release notes in <out-dir>/notes.md.";

/// GitHub refuses release files of 2 GiB or more.
const GITHUB_LIMIT: u64 = 2 << 30;
/// Size of each part of a split image (`split -b 2000m`).
const PART_BYTES: u64 = 2000 << 20;

pub(crate) fn dispatch(args: &[&str], root: impl FnOnce() -> Result<PathBuf>) -> Result<String> {
    match args {
        ["check", version] => {
            let root = root()?;
            let read = |file: &str| fs::read_to_string(root.join(file)).at(&root.join(file));
            let version = parse_version(version)?;
            check(version, &read("CHANGELOG.md")?)?;
            let beta = is_beta(version);
            Ok(format!(
                "BETA={beta}\nDEBUGVOL={}\nTITLE={}",
                debugvol(beta),
                title(version)
            ))
        }
        ["prepare", version, built, out, commit] => {
            let root = root()?;
            let version = parse_version(version)?;
            let read = |file: &str| fs::read_to_string(root.join(file)).at(&root.join(file));
            let changes = check(version, &read("CHANGELOG.md")?)?;
            let out = Path::new(out);
            let assets = out.join("assets");
            fs::create_dir_all(&assets).at(&assets)?;
            let notes = prepare(
                &Progress::new(),
                version,
                Path::new(built),
                &assets,
                out,
                commit,
                &changes,
            )?;
            Ok(format!(
                "Release files: {}\nNotes: {}",
                assets.display(),
                notes.display()
            ))
        }
        [version] if !version.starts_with('-') => run(&root()?, version, false),
        [version, "--dry-run"] | ["--dry-run", version] => run(&root()?, version, true),
        _ => Err(Error::invalid(HELP)),
    }
}

fn run(root: &Path, version: &str, dry_run: bool) -> Result<String> {
    let progress = Progress::new();
    let docker = Docker::new();
    let version = parse_version(version)?;
    let beta = is_beta(version);
    let tag = format!("v{version}");
    let git = || Cmd::new("git").cwd(root);

    let (status, _) = Cmd::new("gh").args(["auth", "status"]).probe()?;
    ensure(status == 0, || "gh is not logged in (gh auth login)".into())?;

    // --- What is released ---------------------------------------------------
    let commit = git().args(["rev-parse", "HEAD"]).text()?.trim().to_owned();
    progress.step(&format!("Release {tag} from commit {commit}"));
    git()
        .args(["fetch", "--quiet", "--tags", "origin"])
        .stream()?;
    let remote = git().args(["branch", "-r", "--contains", &commit]).text()?;
    ensure(!remote.trim().is_empty(), || {
        format!("commit {commit} is not on GitHub; push it first")
    })?;
    let (status, stderr) = git()
        .args(["rev-parse", "-q", "--verify", &format!("refs/tags/{tag}")])
        .probe()?;
    match status {
        0 => return Err(Error::invalid(format!("tag {tag} already exists"))),
        1 => {}
        _ => return Err(Error::invalid(format!("git rev-parse: {}", stderr.trim()))),
    }
    let (status, stderr) = Cmd::new("gh")
        .args(["release", "view", &tag])
        .cwd(root)
        .probe()?;
    ensure(status != 0, || {
        format!("GitHub release {tag} already exists")
    })?;
    ensure(stderr.contains("release not found"), || {
        format!("cannot check GitHub release {tag}: {}", stderr.trim())
    })?;

    let show = |file: &str| git().args(["show", &format!("{commit}:{file}")]).text();
    let changes = check(version, &show("CHANGELOG.md")?)?;

    let out = root.join("build/release").join(&tag);
    let source = out.join("source");
    let assets = out.join("assets");
    docker::remove(&out)?;
    for dir in [
        assets.clone(),
        root.join("build/cargo"),
        root.join("build/images"),
        root.join("build/downloads"),
    ] {
        fs::create_dir_all(&dir).at(&dir)?;
    }

    progress.step(&format!("Cloning {commit}"));
    Cmd::new("git")
        .args(["clone", "--quiet", "--no-local", "--no-checkout"])
        .arg(root)
        .arg(&source)
        .stream()?;
    Cmd::new("git")
        .arg("-C")
        .arg(&source)
        .args([
            "-c",
            "advice.detachedHead=false",
            "checkout",
            "--quiet",
            "--detach",
            &commit,
        ])
        .stream()?;
    for dir in ["build/cargo", "build/images", "build/downloads"] {
        let dir = source.join(dir);
        fs::create_dir_all(&dir).at(&dir)?;
    }

    // --- Build --------------------------------------------------------------
    progress.step("Container images");
    docker.check_engine(&progress)?;
    docker.build(&source, "cross-package", "tillyos-cross-package:trixie")?;
    docker.build(&source, "dev", "magneton-dev:trixie")?;

    let source_mount = |at: &str| docker::mount(&source, at);
    let cargo = |at: &str| docker::mount(&root.join("build/cargo"), at);
    let built_name = format!("release-{tag}");
    let built = root.join("build/images").join(&built_name);
    docker::remove(&built)?;

    progress.step("Building the TillyOS, application and ShellMate packages");
    docker.run_watched(
        &progress,
        "tillyos-release-packages",
        &[
            "--rm",
            "--init",
            "--security-opt",
            "no-new-privileges:true",
            "--cap-drop",
            "ALL",
            "-v",
            &source_mount("/tmp/source")?,
            "-v",
            &cargo("/tmp/source/build/cargo")?,
            "-w",
            "/tmp/source",
            "-e",
            "CARGO_HOME=/tmp/source/build/cargo",
            "-e",
            "PACKAGE_ARCH=arm64",
            "tillyos-cross-package:trixie",
            "cargo",
            "run",
            "--locked",
            "--target-dir",
            "/tmp/source/build/target-package-driver",
            "--bin",
            "tillyos",
            "--",
            "package",
            "build",
        ],
    )?;

    let debugvol = format!("DEBUGVOL={}", debugvol(beta));
    progress.step("Building and validating the installer image (about 30 minutes)");
    docker.run_watched(
        &progress,
        "tillyos-release-image",
        &[
            "--rm",
            "--init",
            "-v",
            &source_mount("/workspace")?,
            "-v",
            &cargo("/workspace/build/cargo")?,
            "-v",
            &docker::mount(&root.join("build/images"), "/workspace/build/images")?,
            "-v",
            &docker::mount(&root.join("build/downloads"), "/workspace/build/downloads")?,
            "-w",
            "/workspace",
            "magneton-dev:trixie",
            "make",
            "installer-build",
            &debugvol,
            "INSTALLER_FLAGS=",
            &format!("OUTPUT=build/images/{built_name}"),
        ],
    )?;

    let notes_path = prepare(&progress, version, &built, &assets, &out, &commit, &changes)?;

    let files = sorted_files(&assets)?;
    let mut listing = format!("Release {tag} is ready in {}", assets.display());
    for file in &files {
        let size = fs::metadata(file).at(file)?.len();
        listing.push_str(&format!("\n  {size:>12}  {}", file_name(file)));
    }
    if dry_run {
        return Ok(format!(
            "{listing}\nDRY RUN: not tagging, pushing or uploading. Notes: {}",
            notes_path.display()
        ));
    }
    println!("{listing}");

    // --- Publish ------------------------------------------------------------
    let kind = if beta { "beta pre-release" } else { "release" };
    print!(
        "Publish TillyOS {version} publicly on GitHub as a {kind} (tag {tag} at {commit})? [y/N] "
    );
    io::stdout().flush().at(Path::new("<stdout>"))?;
    let mut answer = String::new();
    io::stdin()
        .lock()
        .read_line(&mut answer)
        .at(Path::new("<stdin>"))?;
    ensure(matches!(answer.trim(), "y" | "Y" | "yes" | "YES"), || {
        format!(
            "not published; the release files stay in {}",
            assets.display()
        )
    })?;

    git()
        .args([
            "tag",
            "-a",
            &tag,
            "-m",
            &format!("TillyOS {version}"),
            &commit,
        ])
        .stream()?;
    git()
        .args(["push", "origin", &format!("refs/tags/{tag}")])
        .stream()?;
    // gh uploads every file before it publishes the release.
    // A beta is a pre-release and never becomes the "latest" release.
    let channel: &[&str] = if beta {
        &["--prerelease", "--latest=false"]
    } else {
        &["--latest"]
    };
    Cmd::new("gh")
        .args(["release", "create", &tag, "--verify-tag"])
        .args(channel)
        .args(["--title", &title(version), "--notes-file"])
        .arg(&notes_path)
        .args(&files)
        .cwd(root)
        .stream()?;
    let url = Cmd::new("gh")
        .args(["release", "view", &tag, "--json", "url", "--jq", ".url"])
        .cwd(root)
        .text()?;
    Ok(format!("Published: {}", url.trim()))
}

/// Turn the installer build in `built` into the release files in `assets`
/// and write the release notes to `out/notes.md`; returns the notes path.
fn prepare(
    progress: &Progress,
    version: &str,
    built: &Path,
    assets: &Path,
    out: &Path,
    commit: &str,
    changes: &str,
) -> Result<PathBuf> {
    let compressed = format!("{IMAGE}.zst");
    ensure(built.join(&compressed).is_file(), || {
        format!("the build produced no {compressed}")
    })?;
    // The Release workflow checks the raw image during installation testing.
    // Its publish job receives the tested compressed file and both checksums.
    let sums = images::verify_image_manifest(built, Some(IMAGE))
        .map_err(|error| Error::invalid(format!("build checksums do not match: {error}")))?;
    let raw_sha = sums.get(IMAGE).ok_or_else(|| {
        Error::invalid(format!("no checksum for {IMAGE} in the build's SHA256SUMS"))
    })?;
    ensure(sums.contains_key(&compressed), || {
        format!("no checksum for {compressed} in the build's SHA256SUMS")
    })?;

    // --- Assets -------------------------------------------------------------
    let name = format!("tillyos-{version}-magneton-dvd-arm64.img");
    let report = format!("tillyos-{version}-build-report.txt");
    let pins = format!("tillyos-{version}-source.json");
    let zst = assets.join(format!("{name}.zst"));
    // Move the large image rather than copy it: runner disks are small.
    let from = built.join(&compressed);
    if fs::rename(&from, &zst).is_err() {
        fs::copy(&from, &zst).at(&from)?;
    }
    for (from, to) in [
        (built.join("reports/build-report.txt"), assets.join(&report)),
        (built.join("reports/source.json"), assets.join(&pins)),
    ] {
        fs::copy(&from, &to).at(&from)?;
    }
    let zst_sha = sha256_file(&zst)?;
    let parts = split(&zst, GITHUB_LIMIT, PART_BYTES)?;
    if !parts.is_empty() {
        progress.note(&format!(
            "Image split into {} parts under 2 GiB",
            parts.len()
        ));
    }
    let mut sums = format!("{raw_sha}  {name}\n{zst_sha}  {name}.zst\n");
    for file in parts.iter().chain([&report, &pins]) {
        sums.push_str(&format!("{}  {file}\n", sha256_file(&assets.join(file))?));
    }
    fsutil::write(&assets.join("SHA256SUMS"), sums)?;
    let notes_path = out.join("notes.md");
    fsutil::write(
        &notes_path,
        notes(
            version,
            commit,
            &name,
            changes,
            !parts.is_empty(),
            raw_sha,
            is_beta(version),
        ),
    )?;

    Ok(notes_path)
}

/// Return the project changelog section used as the installer release notes.
fn check(version: &str, changelog: &str) -> Result<String> {
    release_notes(changelog, version).ok_or_else(|| {
        Error::invalid(format!(
            "CHANGELOG.md has no '## {version}' section with the release notes"
        ))
    })
}

/// A beta keeps the TILLYOSLOG volume, so testers can send installer logs.
fn debugvol(beta: bool) -> &'static str {
    if beta { "--debugvol" } else { "" }
}

/// `X.Y.Z`, each part one or more digits.
fn parse_version(version: &str) -> Result<&str> {
    let parts: Vec<_> = version.split('.').collect();
    ensure(
        parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())),
        || format!("the version must be X.Y.Z (got '{version}')\n{HELP}"),
    )?;
    Ok(version)
}

/// 0.Y.Z versions are betas (live-testing releases).
fn is_beta(version: &str) -> bool {
    version.starts_with("0.")
}

fn title(version: &str) -> String {
    if is_beta(version) {
        format!("TillyOS {version} (beta)")
    } else {
        format!("TillyOS {version}")
    }
}

/// The body of `## X.Y.Z` (or `## vX.Y.Z`, `## [X.Y.Z]`) in CHANGELOG.md, up
/// to the next `## ` heading; `None` if it is missing or empty.
fn release_notes(changelog: &str, version: &str) -> Option<String> {
    let headings = [
        version.to_owned(),
        format!("v{version}"),
        format!("[{version}]"),
    ];
    let mut body = Vec::new();
    let mut found = false;
    for line in changelog.lines() {
        if line.starts_with("## ") {
            if found {
                break;
            }
            let heading = line.split_whitespace().nth(1).unwrap_or_default();
            found = headings.iter().any(|candidate| candidate == heading);
        } else if found {
            body.push(line);
        }
    }
    let body = body.join("\n");
    let body = body.trim_end();
    (!body.trim().is_empty()).then(|| body.to_owned())
}

/// Split `file` into `file.partNN` pieces of `part` bytes when it is `limit`
/// bytes or more, deleting the whole file; returns the part names, or none.
fn split(file: &Path, limit: u64, part: u64) -> Result<Vec<String>> {
    let size = fs::metadata(file).at(file)?.len();
    if size < limit {
        return Ok(Vec::new());
    }
    ensure(size.div_ceil(part) <= 100, || {
        format!("{} needs more than 100 parts", file.display())
    })?;
    let mut input = File::open(file).at(file)?;
    let mut names = Vec::new();
    for index in 0..size.div_ceil(part) {
        let name = format!("{}.part{index:02}", file_name(file));
        let path = file.with_file_name(&name);
        let mut output = File::create_new(&path).at(&path)?;
        let copied = io::copy(&mut (&mut input).take(part), &mut output).at(&path)?;
        ensure(copied > 0, || format!("{} ended early", file.display()))?;
        names.push(name);
    }
    fs::remove_file(file).at(file)?;
    Ok(names)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn sorted_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).at(dir)? {
        files.push(entry.at(dir)?.path());
    }
    files.sort();
    Ok(files)
}

const REPO: &str = "https://github.com/macg4dave/TillyOS";
/// The public release key the Release workflow attaches to stable releases.
const RELEASE_KEY: &str = "tillyos-release-signing-key.asc";

fn notes(
    version: &str,
    commit: &str,
    name: &str,
    changes: &str,
    split: bool,
    raw_sha: &str,
    beta: bool,
) -> String {
    let tag = format!("v{version}");
    let download = if split {
        format!(
            "Download every `{name}.zst.partNN` file and `SHA256SUMS`, then join the parts.\n\n\
             Linux or macOS:\n\n\
             ```sh\ncat {name}.zst.part* > {name}.zst\n```\n\n\
             Windows (Command Prompt, in the download folder):\n\n\
             ```bat\ncopy /b {name}.zst.part00+{name}.zst.part01 {name}.zst\n```\n\n\
             List every part, in order, if there are more than two."
        )
    } else {
        format!("Download `{name}.zst` and `SHA256SUMS`.")
    };
    let banner = if beta {
        format!(
            "> [!WARNING]\n\
             > **This is a beta, live-testing release.** It is for testers with a backup and\n\
             > ChromeOS recovery media. Installing it erases ChromeOS on the internal drive.\n\
             > Expect bugs, and please [report them]({REPO}/blob/{tag}/readme.md#reporting-problems).\n\n"
        )
    } else {
        String::new()
    };
    let logs = if beta {
        "\n\nThe USB stick also has a small `TILLYOSLOG` drive. The installer writes its \
         logs there as it runs. If an installation fails, plug the stick into another \
         computer and attach the newest `boot-N` folder to your report. If Windows offers \
         to format the stick's other partitions, choose **Cancel**."
    } else {
        ""
    };
    // Stable releases sign SHA256SUMS in the Release workflow.
    let signature = if beta {
        String::new()
    } else {
        format!(
            "\n\nStable releases sign `SHA256SUMS` with the TillyOS release key. To check \
             the signature, download `SHA256SUMS.gpg` and `{RELEASE_KEY}` too, compare the \
             key fingerprint with the one in [RELEASING.md]({REPO}/blob/{tag}/docs/RELEASING.md#release-signing-key), \
             then:\n\n\
             ```sh\ngpg --show-keys {RELEASE_KEY}\n\
             gpg --no-default-keyring --keyring ./tillyos-release.kbx --import {RELEASE_KEY}\n\
             gpg --no-default-keyring --keyring ./tillyos-release.kbx --verify SHA256SUMS.gpg SHA256SUMS\n```"
        )
    };
    format!(
        "{banner}TillyOS {version}: Debian 13 for Magneton Chromebooks (MediaTek MT8186, ARM64).

## Changes

{changes}

## Install

{download}

Check the download and decompress it. On Linux:

```sh
sha256sum --check --ignore-missing SHA256SUMS
zstd -d {name}.zst
```

On Windows, decompress it with [7-Zip](https://www.7-zip.org/) and compare
`Get-FileHash {name}` in PowerShell with the `{name}` line of `SHA256SUMS`.{signature}

Write `{name}` to a USB stick or SD card of at least 8 GB (this erases the
stick), then follow the [installation guide]({REPO}/blob/{tag}/readme.md).
The image carries everything a default installation needs, so no network is
required; with one, the installer also uses Debian's mirror and security
updates.{logs}

## Report a problem

- [Report a bug]({REPO}/issues/new/choose): installer, boot or hardware problems.
- [Questions and test results]({REPO}/discussions)
- Security problems: [report privately]({REPO}/security/advisories/new), not in a public issue.

Include the release (`{version}`), what you did, what happened and any logs.
Remove passwords, Wi-Fi details and personal information first.

## Build

- Source: commit `{commit}` (tag `{tag}`)
- Image SHA-256: `{raw_sha}` (`{name}`)
- Build report and pinned sources: `tillyos-{version}-build-report.txt`, `tillyos-{version}-source.json`
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tillyos::fsutil::TempDir;

    #[test]
    fn versions_are_three_numbers() {
        for good in ["1.0.0", "10.2.33"] {
            assert!(parse_version(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "1.0",
            "1.0.0.0",
            "v1.0.0",
            "1..0",
            ".1.0",
            "1.0.",
            "1.0.0~dev1",
            "1.a.0",
        ] {
            assert!(parse_version(bad).is_err(), "{bad}");
        }
        assert!(dispatch(&["--dry-run"], || Ok(PathBuf::new())).is_err());
        assert!(dispatch(&[], || Ok(PathBuf::new())).is_err());
    }

    #[test]
    fn release_notes_come_from_the_project_changelog() {
        let changelog = "# TillyOS changelog\n\n## Unreleased\n- next\n\n\
                         ## 1.0.0\n- first\n- second\n\n## 0.9.0\n- old\n";
        assert_eq!(
            release_notes(changelog, "1.0.0").as_deref(),
            Some("- first\n- second")
        );
        assert_eq!(
            release_notes("## [2.0.0]\n- big\n", "2.0.0").as_deref(),
            Some("- big")
        );
        assert_eq!(
            release_notes("## v3.0.0\n- v\n", "3.0.0").as_deref(),
            Some("- v")
        );
        assert_eq!(
            release_notes("## 1.0.0\n\n## 0.9.0\n- old\n", "1.0.0"),
            None
        );
        assert_eq!(release_notes(changelog, "1.0"), None);
    }

    #[test]
    fn large_images_split_into_ordered_parts_that_join_back() -> Result<()> {
        let dir = TempDir::new("tillyos-release-split-")?;
        let file = dir.path().join("image.img.zst");
        let data: Vec<u8> = (0..=250u8).collect();
        fs::write(&file, &data).at(&file)?;
        assert!(split(&file, 1000, 100)?.is_empty());
        assert!(file.exists());
        let parts = split(&file, 251, 100)?;
        assert_eq!(
            parts,
            [
                "image.img.zst.part00",
                "image.img.zst.part01",
                "image.img.zst.part02"
            ]
        );
        assert!(!file.exists());
        let mut joined = Vec::new();
        for part in &parts {
            joined.extend(fs::read(dir.path().join(part)).at(dir.path())?);
        }
        assert_eq!(joined, data);
        Ok(())
    }

    #[test]
    fn notes_explain_how_to_get_a_split_or_whole_image() {
        let whole = notes("1.0.0", "abc", "img", "- change", false, "f00", false);
        assert!(whole.contains("Download `img.zst` and `SHA256SUMS`."));
        assert!(whole.contains("blob/v1.0.0/readme.md"));
        assert!(whole.contains("- change") && whole.contains("`f00`"));
        assert!(whole.contains("/issues/new/choose"));
        assert!(!whole.contains("beta") && !whole.contains("TILLYOSLOG"));
        assert!(whole.contains("--verify SHA256SUMS.gpg SHA256SUMS"));
        assert!(whole.contains("blob/v1.0.0/docs/RELEASING.md#release-signing-key"));
        let beta = notes("0.6.0", "abc", "img", "- change", false, "f00", true);
        assert!(!beta.contains("SHA256SUMS.gpg"));
        let parts = notes("1.0.0", "abc", "img", "- change", true, "f00", false);
        assert!(parts.contains("cat img.zst.part* > img.zst"));
        assert!(parts.contains("copy /b img.zst.part00+img.zst.part01 img.zst"));
    }

    #[test]
    fn check_needs_a_changelog_section_for_the_installer_release() {
        let changelog = "# C\n\n## Unreleased\n\n## 0.5.0 (beta, 2026-12-05)\n- first\n\n## Development history\n- old\n";
        assert_eq!(check("0.5.0", changelog).ok().as_deref(), Some("- first"));
        assert!(check("0.6.0", changelog).is_err());
        assert!(check("0.5.0", "## Unreleased\n- next\n").is_err());
        assert_eq!(debugvol(true), "--debugvol");
        assert_eq!(debugvol(false), "");
    }

    #[test]
    fn prepare_uses_the_compressed_artifact_and_preserves_the_raw_checksum() -> Result<()> {
        let dir = TempDir::new("tillyos-release-prepare-")?;
        let built = dir.path().join("built");
        fs::create_dir_all(built.join("reports")).at(&built)?;
        let raw = built.join(IMAGE);
        let zst = built.join(format!("{IMAGE}.zst"));
        fs::write(&raw, b"raw image").at(&raw)?;
        fs::write(&zst, b"compressed").at(&zst)?;
        let raw_sha = sha256_file(&raw)?;
        let zst_sha = sha256_file(&zst)?;
        let manifest = built.join("SHA256SUMS");
        fs::write(&manifest, format!("{raw_sha}  {IMAGE}\n")).at(&manifest)?;
        fs::write(built.join("reports/build-report.txt"), "report").at(&built)?;
        fs::write(built.join("reports/source.json"), "{}").at(&built)?;
        let out = dir.path().join("out");
        let assets = out.join("assets");
        fs::create_dir_all(&assets).at(&assets)?;

        let progress = Progress::new();
        let prepare_release = || {
            prepare(
                &progress, "0.5.0", &built, &assets, &out, "abc123", "- first",
            )
        };
        assert!(prepare_release().is_err_and(|error| error.to_string().contains("no checksum")));

        fs::write(
            &manifest,
            format!("{raw_sha}  {IMAGE}\n{zst_sha}  {IMAGE}.zst\n"),
        )
        .at(&manifest)?;
        fs::write(&raw, b"corrupt raw image").at(&raw)?;
        assert!(
            prepare_release().is_err_and(|error| error.to_string().contains("SHA256 mismatch"))
        );

        fs::remove_file(&raw).at(&raw)?;
        fs::write(&zst, b"corrupt compressed image").at(&zst)?;
        assert!(
            prepare_release().is_err_and(|error| error.to_string().contains("SHA256 mismatch"))
        );
        fs::write(&zst, b"compressed").at(&zst)?;

        let notes = prepare_release()?;
        let names: Vec<_> = sorted_files(&assets)?
            .iter()
            .map(|f| file_name(f))
            .collect();
        assert_eq!(
            names,
            [
                "SHA256SUMS",
                "tillyos-0.5.0-build-report.txt",
                "tillyos-0.5.0-magneton-dvd-arm64.img.zst",
                "tillyos-0.5.0-source.json"
            ]
        );
        let sums = fs::read_to_string(assets.join("SHA256SUMS")).at(&assets)?;
        assert!(sums.contains(&format!(
            "{raw_sha}  tillyos-0.5.0-magneton-dvd-arm64.img\n"
        )));
        assert!(sums.contains(&format!(
            "{zst_sha}  tillyos-0.5.0-magneton-dvd-arm64.img.zst\n"
        )));
        let notes = fs::read_to_string(&notes).at(&notes)?;
        assert!(notes.starts_with("> [!WARNING]") && notes.contains("commit `abc123`"));
        Ok(())
    }

    #[test]
    fn zero_versions_are_betas_with_logs_and_a_warning() {
        assert!(is_beta("0.5.0") && is_beta("0.10.2"));
        assert!(!is_beta("1.0.0") && !is_beta("10.0.0"));
        assert_eq!(title("0.5.0"), "TillyOS 0.5.0 (beta)");
        assert_eq!(title("1.0.0"), "TillyOS 1.0.0");
        let beta = notes("0.5.0", "abc", "img", "- change", false, "f00", true);
        assert!(beta.starts_with("> [!WARNING]"));
        assert!(beta.contains("live-testing release"));
        assert!(beta.contains("blob/v0.5.0/readme.md#reporting-problems"));
        assert!(beta.contains("`TILLYOSLOG`"));
    }
}
