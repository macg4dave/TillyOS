use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, path_occupied, sha256_file};
use tillyos::process::Cmd;

pub(crate) const HELP: &str = "\
Usage:
  tillyos image list
  tillyos image validate <directory>
  tillyos image decompress <directory>
  tillyos image download [--run-id <id>] [--repository <owner/repo>]
      [--destination <directory>] [--artifact-name <name>] [--metadata-only | --reports-only]";

pub(crate) fn dispatch(args: &[&str], root: impl FnOnce() -> Result<PathBuf>) -> Result<String> {
    match args {
        [] | ["help" | "--help" | "-h"] => Ok(HELP.into()),
        ["list"] => list(&root()?.join("build/images")),
        ["validate" | "verify", directory] => {
            let directory = Path::new(directory);
            validate(directory, &checksums(directory)?)
        }
        ["decompress", directory] => {
            let directory = Path::new(directory);
            Ok(format!(
                "Rufus image: {}",
                decompress(&root()?, directory)?.display()
            ))
        }
        ["download", options @ ..] => crate::artifact::download(&root()?, options),
        _ => Err(Error::invalid(HELP)),
    }
}

pub(crate) type Checksums = BTreeMap<String, String>;

pub(crate) fn safe_component(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\:<>\"|?*".contains(c))
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit())
}

pub(crate) fn checksum(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn checksums(directory: &Path) -> Result<Checksums> {
    let manifest = directory.join("SHA256SUMS");
    let mut records = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for line in fs::read_to_string(&manifest)
        .at(&manifest)?
        .lines()
        .filter(|line| !line.trim().is_empty())
    {
        let (hash, name) = line
            .split_once(char::is_whitespace)
            .ok_or_else(|| Error::invalid("Malformed SHA256SUMS entry"))?;
        let name = name.trim_start();
        let name = name.strip_prefix('*').unwrap_or(name);
        let name = name.strip_prefix("./").unwrap_or(name);
        ensure(safe_component(name) && checksum(hash), || {
            format!("Invalid checksum entry for {name:?}")
        })?;
        ensure(seen.insert(name.to_lowercase()), || {
            format!("Duplicate checksum entry for {name}")
        })?;
        records.insert(name.to_owned(), hash.to_ascii_lowercase());
    }
    Ok(records)
}

pub(crate) fn verify_file(path: &Path, expected: &str) -> Result<()> {
    ensure(sha256_file(path)? == expected, || {
        format!("SHA256 mismatch: {}", path.display())
    })
}

/// Verify every file listed in `directory/SHA256SUMS`.
pub(crate) fn verify_directory(directory: &Path) -> Result<Checksums> {
    verify_image_manifest(directory, None)
}

/// A compressed-only artifact may omit its raw image and carry its checksum.
pub(crate) fn verify_image_manifest(
    directory: &Path,
    optional_raw_image: Option<&str>,
) -> Result<Checksums> {
    let sums = checksums(directory)?;
    ensure(!sums.is_empty(), || {
        format!("{}/SHA256SUMS lists no files", directory.display())
    })?;
    for (name, expected) in &sums {
        let path = directory.join(name);
        if optional_raw_image == Some(name.as_str()) && !path_occupied(&path)? {
            continue;
        }
        verify_file(&path, expected)?;
    }
    Ok(sums)
}

fn validate(directory: &Path, sums: &Checksums) -> Result<String> {
    let mut passes = Vec::new();
    let mut image_verified = false;
    for (name, expected) in sums {
        let path = directory.join(name);
        if path_occupied(&path)? {
            verify_file(&path, expected)?;
            image_verified |= name.ends_with(".img") || name.ends_with(".img.zst");
            passes.push(format!("PASS {} SHA256 {expected}", path.display()));
        }
    }
    ensure(image_verified, || {
        "No image found for recorded checksums".into()
    })?;
    Ok(passes.join("\n"))
}

pub(crate) fn compressed_image(sums: &Checksums) -> Result<(&str, &str)> {
    let mut images = sums.iter().filter(|(name, _)| name.ends_with(".img.zst"));
    let entry = images
        .next()
        .filter(|_| images.next().is_none())
        .ok_or_else(|| Error::invalid("Expected exactly one compressed-image checksum"))?;
    Ok((entry.0, entry.1))
}

fn decompress(root: &Path, directory: &Path) -> Result<PathBuf> {
    let sums = checksums(directory)?;
    let (compressed, hash) = compressed_image(&sums)?;
    let raw = compressed
        .strip_suffix(".zst")
        .ok_or_else(|| Error::invalid("Missing .zst suffix"))?;
    let raw_hash = sums
        .get(raw)
        .ok_or_else(|| Error::invalid("Missing raw-image checksum"))?;
    let output = directory.join(raw);
    let input = directory.join(compressed);
    if path_occupied(&output)? {
        verify_file(&output, raw_hash)?;
        if path_occupied(&input)? {
            verify_file(&input, hash)?;
        }
        return Ok(output);
    }
    verify_file(&input, hash)?;
    let staging = TempDir::new_in(directory, ".decompress-")?;
    let partial = staging.path().join(raw);
    let command = if cfg!(windows) {
        let absolute = fs::canonicalize(&input).at(&input)?;
        let root_path = fs::canonicalize(root).at(root)?;
        let relative = absolute.strip_prefix(root_path).map_err(|_| {
            Error::invalid("Docker decompression requires an image inside the checkout")
        })?;
        Cmd::new("docker")
            .cwd(root)
            .args(["compose", "run", "--rm", "-T", "dev", "zstd", "-dc", "--"])
            .arg(format!(
                "/workspace/{}",
                relative.to_string_lossy().replace('\\', "/")
            ))
    } else {
        Cmd::new("zstd").args(["-dc", "--"]).arg(&input)
    };
    if let Err(error) = command
        .stdout_to(&partial)
        .and_then(|()| verify_file(&partial, raw_hash))
    {
        if partial.is_file() {
            let suffix = staging
                .path()
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            let retained = directory.join(format!("{raw}{suffix}.partial"));
            fs::rename(&partial, &retained).at(&retained)?;
            return Err(Error::invalid(format!(
                "{error}. Partial retained at {}",
                retained.display()
            )));
        }
        return Err(error);
    }
    match fs::hard_link(&partial, &output) {
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            verify_file(&output, raw_hash)?
        }
        result => result.at(&output)?,
    }
    Ok(output)
}

fn list(root: &Path) -> Result<String> {
    let mut lines = Vec::new();
    if !path_occupied(root)? {
        return Ok(String::new());
    }
    for directory in sorted_entries(root)? {
        if !directory.is_dir() {
            continue;
        }
        lines.push(directory.display().to_string());
        for file in sorted_entries(&directory)? {
            if file
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.contains(".img"))
                && file.is_file()
            {
                lines.push(format!(
                    "  {}: {} bytes",
                    file.file_name().unwrap_or_default().to_string_lossy(),
                    fs::metadata(&file).at(&file)?.len()
                ));
            }
        }
        for report in [
            directory.join("reports/build-report.txt"),
            directory.join("build-report.txt"),
        ] {
            if report.is_file() {
                let text = fs::read_to_string(&report).at(&report)?;
                if let Some(title) = text.lines().next().filter(|line| !line.is_empty()) {
                    lines.push(format!("  source: {title}"));
                    break;
                }
            }
        }
        let sums = directory.join("SHA256SUMS");
        if sums.is_file() {
            lines.push(fs::read_to_string(&sums).at(&sums)?.trim_end().to_owned());
        }
    }
    Ok(lines.join("\n"))
}

fn sorted_entries(root: &Path) -> Result<Vec<PathBuf>> {
    let mut entries = fs::read_dir(root)
        .at(root)?
        .map(|entry| entry.map(|entry| entry.path()).at(root))
        .collect::<Result<Vec<_>>>()?;
    entries.sort();
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tillyos::fsutil::sha256_bytes;

    #[test]
    fn lists_candidates_alongside_unrelated_files() -> Result<()> {
        let work = TempDir::new("image-list-")?;
        let candidate = work.path().join("candidate");
        let notes = work.path().join("notes.txt");
        fs::create_dir(&candidate).at(&candidate)?;
        fs::write(&notes, b"local notes").at(&notes)?;
        let image = candidate.join("candidate.img");
        fs::write(&image, b"image").at(&image)?;

        let output = list(work.path())?;
        assert_eq!(
            output,
            format!("{}\n  candidate.img: 5 bytes", candidate.display())
        );
        Ok(())
    }

    #[test]
    fn parses_gnu_checksums_and_validates_a_local_image() -> Result<()> {
        let work = TempDir::new("image-check-")?;
        let image = work.path().join("candidate.img");
        let manifest = work.path().join("SHA256SUMS");
        fs::write(&image, b"correct").at(&image)?;
        fs::write(
            &manifest,
            format!("{} *./candidate.img\n", sha256_bytes(b"correct")),
        )
        .at(&manifest)?;
        let sums = checksums(work.path())?;
        assert!(validate(work.path(), &sums)?.contains("PASS"));
        let directory = work.path().to_string_lossy();
        assert!(
            dispatch(&["validate", &directory], || {
                Err(Error::invalid("no checkout"))
            })?
            .contains("PASS")
        );
        fs::write(&image, b"bad").at(&image)?;
        assert!(validate(work.path(), &sums).is_err());
        assert_eq!(fs::read(&image).at(&image)?, b"bad");
        fs::remove_file(&image).at(&image)?;
        assert!(validate(work.path(), &sums).is_err());
        Ok(())
    }

    #[test]
    fn a_verified_report_cannot_stand_in_for_an_installer_image() -> Result<()> {
        let work = TempDir::new("image-check-")?;
        let dir = work.path();
        let manifest = dir.join("SHA256SUMS");
        let report = dir.join("report.txt");
        let compressed = dir.join("candidate.img.zst");
        fs::write(&report, b"report").at(&report)?;
        fs::write(
            &manifest,
            format!(
                "{}  report.txt\n{}  candidate.img\n{}  candidate.img.zst\n",
                sha256_bytes(b"report"),
                sha256_bytes(b"raw"),
                sha256_bytes(b"compressed"),
            ),
        )
        .at(&manifest)?;
        let sums = checksums(dir)?;
        assert!(validate(dir, &sums).is_err());
        fs::write(&compressed, b"compressed").at(&compressed)?;
        assert!(validate(dir, &sums)?.contains("candidate.img.zst"));
        fs::write(&report, b"corrupt").at(&report)?;
        assert!(validate(dir, &sums).is_err());
        Ok(())
    }

    #[test]
    fn rejects_ambiguous_and_unsafe_checksum_entries() -> Result<()> {
        let work = TempDir::new("image-manifest-")?;
        let manifest = work.path().join("SHA256SUMS");
        let hash = "0".repeat(64);
        for entries in [
            format!("{hash}  ../candidate.img\n"),
            format!("{hash}  ..\\candidate.img\n"),
            format!("{hash}  candidate.img:alternate\n"),
            format!("{hash}  ./candidate.img\n{hash} *CANDIDATE.IMG\n"),
        ] {
            fs::write(&manifest, entries).at(&manifest)?;
            assert!(checksums(work.path()).is_err());
        }
        Ok(())
    }
}
