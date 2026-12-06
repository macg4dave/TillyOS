use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, path_occupied, replace_file, walk};
use tillyos::process::Cmd;

use crate::images::{checksum, checksums, compressed_image, safe_component, verify_file};

const ARTIFACT: &str = "tillyos-magneton-debian13-installer-arm64";
const CHUNK: u64 = 8 * 1024 * 1024;
const REPORT_LIMIT: u64 = 10 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
struct Artifact {
    id: u64,
    name: String,
    size_in_bytes: u64,
    digest: Option<String>,
    #[serde(default)]
    expired: bool,
    expires_at: String,
}

#[derive(Deserialize)]
struct Artifacts {
    artifacts: Vec<Artifact>,
}

#[derive(Deserialize)]
struct Runs {
    workflow_runs: Vec<Run>,
}

#[derive(Deserialize)]
struct Run {
    id: u64,
}

struct Options<'a> {
    repository: &'a str,
    name: &'a str,
    run: Option<u64>,
    destination: Option<PathBuf>,
    metadata: bool,
    reports: bool,
}

impl<'a> Options<'a> {
    fn parse(args: &[&'a str]) -> Result<Self> {
        let mut options = Self {
            repository: "macg4dave/TillyOS",
            name: ARTIFACT,
            run: None,
            destination: None,
            metadata: false,
            reports: false,
        };
        let mut args = args.iter().copied();
        while let Some(option) = args.next() {
            let value = |args: &mut std::iter::Copied<std::slice::Iter<'_, &'a str>>| {
                args.next()
                    .ok_or_else(|| Error::invalid(format!("{option} requires a value")))
            };
            match option {
                "--repository" => options.repository = value(&mut args)?,
                "--artifact-name" => options.name = value(&mut args)?,
                "--destination" => options.destination = Some(PathBuf::from(value(&mut args)?)),
                "--run-id" => {
                    options.run = Some(
                        value(&mut args)?
                            .parse::<u64>()
                            .ok()
                            .filter(|id| *id > 0)
                            .ok_or_else(|| Error::invalid("Invalid workflow run ID"))?,
                    )
                }
                "--metadata-only" => options.metadata = true,
                "--reports-only" => options.reports = true,
                _ => return Err(Error::invalid(format!("Unknown download option {option}"))),
            }
        }
        let valid_repo = |value: &str| {
            !value.is_empty()
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        };
        ensure(
            options
                .repository
                .split_once('/')
                .is_some_and(|(owner, repo)| {
                    valid_repo(owner) && valid_repo(repo) && !matches!(repo, "." | "..")
                }),
            || "Expected repository owner/name".into(),
        )?;
        ensure(!(options.metadata && options.reports), || {
            "Choose metadata-only or reports-only".into()
        })?;
        Ok(options)
    }
}

pub(crate) fn api<T: DeserializeOwned>(endpoint: &str) -> Result<T> {
    let body = Cmd::new("gh").args(["api", endpoint]).output()?;
    serde_json::from_slice(&body).map_err(|_| Error::invalid("Invalid GitHub API response"))
}

/// Download and verify a release workflow ZIP before exposing any of its files.
pub(crate) fn download_verified_zip(
    repository: &str,
    run: &str,
    name: &str,
    directory: &Path,
) -> Result<PathBuf> {
    let artifacts = api(&format!("repos/{repository}/actions/runs/{run}/artifacts"))?;
    let artifact = select(artifacts, name)?
        .ok_or_else(|| Error::invalid(format!("Missing artifact: {name}")))?;
    let hash = artifact
        .digest
        .as_deref()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| checksum(digest))
        .ok_or_else(|| Error::invalid(format!("Missing artifact digest: {name}")))?
        .to_ascii_lowercase();
    fs::create_dir_all(directory).at(directory)?;
    let destination = directory.join(format!("{name}-{}-{hash}", artifact.id));
    if destination.is_dir() {
        return Ok(destination);
    }
    let partial = destination.with_extension("zip.partial");
    if !partial.is_file() || fs::metadata(&partial).at(&partial)?.len() != artifact.size_in_bytes {
        let remote = Remote {
            url: signed_url(repository, artifact.id)?,
            size: artifact.size_in_bytes,
        };
        fetch_archive(remote.size, &partial, 1024 * 1024, |start, end| {
            remote.range(start, end)
        })?;
    }
    if let Err(error) = verify_file(&partial, &hash) {
        fs::remove_file(&partial).at(&partial)?;
        return Err(error);
    }
    let mut archive =
        zip::ZipArchive::new(File::open(&partial).at(&partial)?).map_err(zip_error)?;
    let stage = TempDir::new_in(directory, ".extract-")?;
    archive.extract(stage.path()).map_err(zip_error)?;
    drop(archive);
    fs::rename(stage.path(), &destination).at(&destination)?;
    fs::remove_file(&partial).at(&partial)?;
    Ok(destination)
}

fn select(artifacts: Artifacts, name: &str) -> Result<Option<Artifact>> {
    let mut matching = artifacts
        .artifacts
        .into_iter()
        .filter(|item| !item.expired && item.name == name);
    let first = matching.next();
    ensure(matching.next().is_none(), || {
        format!("More than one unexpired artifact named {name}")
    })?;
    Ok(first)
}

fn find_artifact(options: &Options<'_>) -> Result<(u64, Artifact)> {
    let artifacts = |run| {
        api(&format!(
            "repos/{}/actions/runs/{run}/artifacts?per_page=100",
            options.repository
        ))
    };
    if let Some(run) = options.run {
        let artifact = select(artifacts(run)?, options.name)?
            .ok_or_else(|| Error::invalid("Expected one unexpired candidate artifact"))?;
        return Ok((run, artifact));
    }
    let runs: Runs = api(&format!(
        "repos/{}/actions/workflows/magneton-installer.yml/runs?branch=main&status=success&per_page=30",
        options.repository
    ))?;
    for run in runs.workflow_runs {
        if let Some(artifact) = select(artifacts(run.id)?, options.name)? {
            return Ok((run.id, artifact));
        }
    }
    Err(Error::invalid(
        "No successful run with an unexpired candidate artifact",
    ))
}

pub(crate) fn download(root: &Path, args: &[&str]) -> Result<String> {
    let options = Options::parse(args)?;
    let (run, artifact) = find_artifact(&options)?;
    if options.metadata {
        return tillyos::repo::to_json(&artifact);
    }
    let hash = artifact
        .digest
        .as_deref()
        .and_then(|hash| hash.strip_prefix("sha256:"))
        .filter(|hash| checksum(hash))
        .ok_or_else(|| Error::invalid("Artifact has no valid SHA256 digest"))?;
    let default = if options.reports {
        format!("github-{run}-reports")
    } else {
        format!("github-{run}")
    };
    let mut destination = options
        .destination
        .unwrap_or_else(|| root.join("build/images").join(default));
    if options.reports
        && (path_occupied(&destination.join("artifact.json"))?
            || checksums(&destination).is_ok_and(|sums| {
                compressed_image(&sums).is_ok_and(|(name, _)| destination.join(name).is_file())
            }))
    {
        destination = destination.join(format!("reports-only-{}", artifact.id));
    }
    let metadata = destination.join("artifact.json");
    if !options.reports && cached_candidate(&destination, &metadata, &artifact) {
        return Ok(format!(
            "Reused verified local candidate in {}",
            destination.display()
        ));
    }
    let remote = Remote {
        url: signed_url(options.repository, artifact.id)?,
        size: artifact.size_in_bytes,
    };
    fs::create_dir_all(&destination).at(&destination)?;
    let stage = TempDir::new_in(&destination, ".extract-")?;
    if options.reports {
        extract(
            zip::ZipArchive::new(Ranges::new(&remote)).map_err(zip_error)?,
            stage.path(),
            true,
        )?;
        publish(stage.path(), &destination, None)?;
        return Ok(format!(
            "Downloaded reports to {}. Full checksums require the complete artifact.",
            destination.display()
        ));
    }
    let partial = destination.join(format!(".candidate-{}-{hash}.zip.partial", artifact.id));
    fetch_archive(remote.size, &partial, CHUNK, |start, end| {
        remote.range(start, end)
    })?;
    if let Err(error) = verify_file(&partial, &hash.to_ascii_lowercase()) {
        let rejected = partial.with_extension("rejected");
        fs::rename(&partial, &rejected).at(&rejected)?;
        return Err(Error::invalid(format!(
            "{error}. Rejected ZIP retained at {}",
            rejected.display()
        )));
    }
    let archive = zip::ZipArchive::new(File::open(&partial).at(&partial)?).map_err(zip_error)?;
    extract(archive, stage.path(), false)?;
    let receipt = tillyos::repo::to_json(&artifact)?;
    publish(stage.path(), &destination, Some(&metadata))?;
    replace_file(&metadata, receipt)?;
    fs::remove_file(&partial).at(&partial)?;
    Ok(format!(
        "Verified candidate extracted to {}",
        destination.display()
    ))
}

fn cached_candidate(directory: &Path, metadata: &Path, artifact: &Artifact) -> bool {
    fs::read(metadata)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Artifact>(&bytes).ok())
        .is_some_and(|cached| {
            cached.id == artifact.id
                && cached.digest == artifact.digest
                && !directory.join("candidate.zip.partial").exists()
                && check_image(directory).is_ok()
        })
}

fn check_image(directory: &Path) -> Result<()> {
    let sums = checksums(directory)?;
    let (name, hash) = compressed_image(&sums)?;
    verify_file(&directory.join(name), hash)
}

fn signed_url(repository: &str, id: u64) -> Result<String> {
    let token = Cmd::new("gh")
        .args(["auth", "token"])
        .text()
        .map_err(|_| Error::invalid("Cannot obtain GitHub CLI credentials"))?;
    let token = token.trim();
    ensure(
        !token.is_empty()
            && token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte)),
        || "Invalid GitHub CLI credential".into(),
    )?;
    let config = format!(
        "header = \"Authorization: Bearer {token}\"\nurl = \"https://api.github.com/repos/{repository}/actions/artifacts/{id}/zip\"\n"
    );
    let output = curl()
        .args([
            "--user-agent",
            "TillyOS",
            "--output",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "--write-out",
            "%{http_code}\n%{redirect_url}",
        ])
        .stdin(config.into_bytes())
        .text()
        .map_err(|_| Error::invalid("Artifact redirect request failed"))?;
    let (status, url) = output
        .split_once('\n')
        .ok_or_else(|| Error::invalid("Missing artifact redirect"))?;
    let status = status.trim_end_matches('\r');
    ensure(
        status == "302"
            && url.starts_with("https://")
            && !url
                .chars()
                .any(|c| c.is_control() || matches!(c, '"' | '\\')),
        || format!("Expected HTTPS artifact redirect (HTTP {status})"),
    )?;
    Ok(url.into())
}

fn curl() -> Cmd {
    Cmd::new("curl").args([
        "--disable",
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--max-time",
        "60",
        "--config",
        "-",
    ])
}

struct Remote {
    url: String,
    size: u64,
}

impl Remote {
    fn range(&self, start: u64, end: u64) -> Result<Vec<u8>> {
        let bytes = curl()
            .args(["--location", "--range"])
            .arg(format!("{start}-{end}"))
            .args(["--max-filesize"])
            .arg((end - start + 1).to_string())
            .args(["--write-out", "\n%{http_code} %header{content-range}"])
            .stdin(format!("url = \"{}\"\n", self.url).into_bytes())
            .output()
            .map_err(|_| Error::invalid("Artifact range request failed"))?;
        range_body(bytes, start, end, self.size)
    }
}

fn range_body(mut bytes: Vec<u8>, start: u64, end: u64, size: u64) -> Result<Vec<u8>> {
    let expected = format!("\n206 bytes {start}-{end}/{size}");
    let length = (end - start + 1) as usize;
    ensure(
        bytes.get(length..).is_some_and(|trailer| {
            trailer.strip_prefix(b"\r").unwrap_or(trailer) == expected.as_bytes()
        }),
        || "Artifact server returned an invalid byte range".into(),
    )?;
    bytes.truncate(length);
    Ok(bytes)
}

fn fetch_archive(
    size: u64,
    path: &Path,
    chunk_size: u64,
    fetch: impl Fn(u64, u64) -> Result<Vec<u8>> + Sync,
) -> Result<()> {
    ensure(size > 0, || "Artifact archive is empty".into())?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .at(path)?;
    let mut position = file.metadata().at(path)?.len();
    if position > size {
        drop(file);
        let rejected = path.with_extension("rejected");
        fs::rename(path, &rejected).at(&rejected)?;
        eprintln!("Oversized partial ZIP retained at {}", rejected.display());
        file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(path)
            .at(path)?;
        position = 0;
    }
    while position < size {
        thread::scope(|scope| -> Result<()> {
            let fetch = &fetch;
            let workers = (position..size)
                .step_by(chunk_size as usize)
                .take(8)
                .map(|start| {
                    scope.spawn(move || {
                        let end = start.saturating_add(chunk_size - 1).min(size - 1);
                        let bytes = fetch(start, end)?;
                        ensure(bytes.len() as u64 == end - start + 1, || {
                            "Artifact range was truncated".into()
                        })?;
                        Ok(bytes)
                    })
                })
                .collect::<Vec<_>>();
            for worker in workers {
                let bytes = worker
                    .join()
                    .map_err(|_| Error::invalid("Artifact download worker panicked"))??;
                file.write_all(&bytes).at(path)?;
                position += bytes.len() as u64;
                eprintln!(
                    "Downloaded {} / {} MiB",
                    position / (1024 * 1024),
                    size / (1024 * 1024)
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

struct Ranges<'a> {
    remote: &'a Remote,
    position: u64,
    block_start: u64,
    block: Vec<u8>,
}

impl<'a> Ranges<'a> {
    fn new(remote: &'a Remote) -> Self {
        Self {
            remote,
            position: 0,
            block_start: u64::MAX,
            block: Vec::new(),
        }
    }
}

impl Read for Ranges<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.position >= self.remote.size || buffer.is_empty() {
            return Ok(0);
        }
        let start = self.position / 65536 * 65536;
        if start != self.block_start {
            self.block = self
                .remote
                .range(start, start.saturating_add(65535).min(self.remote.size - 1))
                .map_err(io::Error::other)?;
            self.block_start = start;
        }
        let remaining = &self.block[(self.position - start) as usize..];
        let length = buffer.len().min(remaining.len());
        buffer[..length].copy_from_slice(&remaining[..length]);
        self.position += length as u64;
        Ok(length)
    }
}

impl Seek for Ranges<'_> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let position = match from {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::End(offset) => self.remote.size.checked_add_signed(offset),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
        }
        .filter(|position| *position <= self.remote.size)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Seek outside artifact"))?;
        self.position = position;
        Ok(position)
    }
}

fn zip_error(error: zip::result::ZipError) -> Error {
    Error::invalid(format!("Cannot read candidate ZIP: {error}"))
}

fn report(name: &str) -> bool {
    matches!(
        name,
        "SHA256SUMS"
            | "build-report.txt"
            | "packages.tsv"
            | "host-packages.tsv"
            | "image.sha256"
            | "installer-validation.txt"
            | "kernel-verification.txt"
            | "installer-kernel-verification.txt"
            | "boot-tool-packages.sha256"
            | "fit-description.txt"
    ) || (name.starts_with("reports/")
        && [".txt", ".json", ".tsv"]
            .iter()
            .any(|suffix| name.ends_with(suffix)))
}

fn extract<R: Read + Seek>(
    mut archive: zip::ZipArchive<R>,
    directory: &Path,
    reports: bool,
) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut report_bytes = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(zip_error)?;
        let raw_name = entry.name().map_err(zip_error)?.into_owned();
        if reports && !report(&raw_name) {
            continue;
        }
        let name = raw_name.trim_end_matches('/');
        ensure(
            name.split('/').all(safe_component) && !entry.is_symlink(),
            || "Unsafe ZIP entry".into(),
        )?;
        ensure(seen.insert(name.to_lowercase()), || {
            format!("Duplicate ZIP entry {name}")
        })?;
        if reports {
            report_bytes = report_bytes.saturating_add(entry.size());
            ensure(report_bytes <= REPORT_LIMIT, || {
                "Artifact reports exceed size limit".into()
            })?;
        }
        let target = directory.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&target).at(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).at(parent)?;
            }
            io::copy(
                &mut entry,
                &mut OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .at(&target)?,
            )
            .at(&target)?;
        }
    }
    if reports {
        ensure(
            directory.join("SHA256SUMS").is_file()
                && (directory.join("installer-validation.txt").is_file()
                    || directory
                        .join("reports/validation/validation.json")
                        .is_file()),
            || "Candidate reports are incomplete".into(),
        )
    } else {
        check_image(directory)
    }
}

fn publish(stage: &Path, destination: &Path, receipt: Option<&Path>) -> Result<()> {
    let files = walk(stage)?;
    for path in &files {
        let target = destination.join(path);
        if path_occupied(&target)? {
            let kind = fs::symlink_metadata(&target).at(&target)?.file_type();
            ensure(
                !kind.is_symlink() && kind.is_dir() == stage.join(path).is_dir(),
                || format!("Cannot replace {}", target.display()),
            )?;
        }
    }
    // Invalidate the old receipt before replacing any of its files. A
    // partial publication must not pair a new image with an old artifact ID.
    if let Some(receipt) = receipt {
        ensure(!path_occupied(&stage.join("artifact.json"))?, || {
            "Candidate ZIP contains the reserved artifact.json receipt".into()
        })?;
        match fs::remove_file(receipt) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            result => result.at(receipt)?,
        }
    }
    for path in files {
        let source = stage.join(&path);
        let target = destination.join(path);
        if source.is_dir() {
            fs::create_dir_all(&target).at(&target)?;
        } else {
            fs::rename(&source, &target).at(&target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tillyos::fsutil::sha256_bytes;
    use zip::write::SimpleFileOptions;

    fn zip(files: &[(&str, &[u8])]) -> Result<zip::ZipArchive<Cursor<Vec<u8>>>> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .map_err(zip_error)?;
            writer.write_all(contents).at(Path::new("test ZIP"))?;
        }
        zip::ZipArchive::new(writer.finish().map_err(zip_error)?).map_err(zip_error)
    }

    #[test]
    fn verifies_archive_contents_before_publishing_over_an_existing_candidate() -> Result<()> {
        let existing = TempDir::new("existing-")?;
        let stage = TempDir::new("stage-")?;
        let name = "candidate.img.zst";
        let original = existing.path().join(name);
        fs::write(&original, b"original").at(&original)?;
        let metadata = existing.path().join("artifact.json");
        fs::write(&metadata, b"previous artifact receipt").at(&metadata)?;
        let wrong = format!("{}  {name}\n", "0".repeat(64));
        assert!(
            extract(
                zip(&[(name, b"corrupt"), ("SHA256SUMS", wrong.as_bytes())])?,
                stage.path(),
                false
            )
            .is_err()
        );
        assert_eq!(fs::read(&original).at(&original)?, b"original");
        assert_eq!(
            fs::read(&metadata).at(&metadata)?,
            b"previous artifact receipt"
        );
        let correct_stage = TempDir::new("stage-")?;
        let valid = format!("{}  ./{name}\n", sha256_bytes(b"new"));
        extract(
            zip(&[(name, b"new"), ("SHA256SUMS", valid.as_bytes())])?,
            correct_stage.path(),
            false,
        )?;
        publish(correct_stage.path(), existing.path(), Some(&metadata))?;
        assert_eq!(fs::read(&original).at(&original)?, b"new");
        assert!(!path_occupied(&metadata)?);
        Ok(())
    }

    #[test]
    fn reports_only_keeps_current_and_legacy_layouts_and_skips_images() -> Result<()> {
        for validation in [
            "installer-validation.txt",
            "reports/validation/validation.json",
        ] {
            let stage = TempDir::new("report-stage-")?;
            extract(
                zip(&[
                    ("candidate.img.zst", b"image"),
                    ("SHA256SUMS", b"sums"),
                    (validation, b"PASS"),
                ])?,
                stage.path(),
                true,
            )?;
            assert!(!stage.path().join("candidate.img.zst").exists());
            assert!(stage.path().join(validation).is_file());
        }
        let stage = TempDir::new("report-stage-")?;
        assert!(extract(zip(&[("SHA256SUMS", b"sums")])?, stage.path(), true).is_err());
        Ok(())
    }

    #[test]
    fn rejects_unsafe_zip_paths() -> Result<()> {
        let stage = TempDir::new("stage-")?;
        let archive = zip(&[("../outside.txt", b"fixture")])?;
        assert!(extract(archive, stage.path(), false).is_err());
        Ok(())
    }

    #[test]
    fn requires_an_exact_http_range_and_size() -> Result<()> {
        assert_eq!(
            range_body(b"abc\n206 bytes 0-2/5".to_vec(), 0, 2, 5)?,
            b"abc"
        );
        assert!(range_body(b"abc\n200 bytes 0-2/5".to_vec(), 0, 2, 5).is_err());
        assert_eq!(
            range_body(b"abc\r\n206 bytes 0-2/5".to_vec(), 0, 2, 5)?,
            b"abc"
        );
        assert!(range_body(b"ab\n206 bytes 0-2/5".to_vec(), 0, 2, 5).is_err());
        Ok(())
    }

    #[test]
    fn remote_zip_reader_rejects_seeks_outside_the_archive() -> Result<()> {
        let remote = Remote {
            url: "https://example.invalid".into(),
            size: 10,
        };
        let mut reader = Ranges::new(&remote);
        assert_eq!(
            reader
                .seek(SeekFrom::End(-3))
                .at(Path::new("fixture ZIP"))?,
            7
        );
        assert!(reader.seek(SeekFrom::Current(4)).is_err());
        assert!(reader.seek(SeekFrom::End(-11)).is_err());
        Ok(())
    }

    #[test]
    fn download_preserves_completed_ranges_and_resumes() -> Result<()> {
        let stage = TempDir::new("range-stage-")?;
        let partial = stage.path().join("partial");
        let size = CHUNK + 4;
        assert!(
            fetch_archive(size, &partial, CHUNK, |start, _| {
                if start == 0 {
                    Ok(vec![0x41; CHUNK as usize])
                } else {
                    Err(Error::invalid("transport interrupted"))
                }
            })
            .is_err()
        );
        assert_eq!(fs::metadata(&partial).at(&partial)?.len(), CHUNK);
        fetch_archive(size, &partial, CHUNK, |start, end| {
            assert_eq!((start, end), (CHUNK, size - 1));
            Ok(b"rest".to_vec())
        })?;
        assert!(fs::read(&partial).at(&partial)?.ends_with(b"rest"));
        Ok(())
    }

    #[test]
    fn download_restarts_after_an_oversized_partial_archive() -> Result<()> {
        let stage = TempDir::new("range-stage-")?;
        let partial = stage.path().join("candidate.zip.partial");
        fs::write(&partial, b"oversized").at(&partial)?;
        fetch_archive(4, &partial, 4, |start, end| {
            assert_eq!((start, end), (0, 3));
            Ok(b"new!".to_vec())
        })?;
        assert_eq!(fs::read(&partial).at(&partial)?, b"new!");
        let rejected = partial.with_extension("rejected");
        assert_eq!(fs::read(&rejected).at(&rejected)?, b"oversized");
        Ok(())
    }

    #[test]
    fn selects_named_unexpired_artifact() -> Result<()> {
        let artifact = |name: &str, expired| Artifact {
            id: if expired { 1 } else { 2 },
            name: name.into(),
            size_in_bytes: 1,
            digest: None,
            expired,
            expires_at: String::new(),
        };
        let selected = select(
            Artifacts {
                artifacts: vec![
                    artifact(ARTIFACT, true),
                    artifact("another", false),
                    artifact(ARTIFACT, false),
                ],
            },
            Options::parse(&[])?.name,
        )?;
        assert_eq!(selected.map(|item| item.id), Some(2));
        assert!(
            select(
                Artifacts {
                    artifacts: vec![artifact("custom", false), artifact("custom", false)]
                },
                "custom"
            )
            .is_err()
        );
        Ok(())
    }
}
