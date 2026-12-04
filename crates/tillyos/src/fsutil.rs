//! Digests, owned temporary directories and partition-range copies.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::error::{Error, IoContext, Result, ensure};

const CHUNK: usize = 8 * 1024 * 1024;

pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(DIGITS[usize::from(b >> 4)] as char);
        out.push(DIGITS[usize::from(b & 0xf)] as char);
    }
    out
}

pub fn sha256_bytes(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    // Inspect the path before opening it, since opening a FIFO can block.
    ensure(fs::metadata(path).at(path)?.is_file(), || {
        format!("expected a regular file for SHA256: {}", path.display())
    })?;
    let file = File::open(path).at(path)?;
    hash_reader(file).map(|(digest, _)| digest).at(path)
}

/// Hash a complete sector range without copying it to a second file.
#[cfg(unix)]
pub(crate) fn sha256_sectors(path: &Path, first: u64, sectors: u64) -> Result<String> {
    let start = first
        .checked_mul(512)
        .ok_or_else(|| Error::invalid("partition offset overflow"))?;
    let length = sectors
        .checked_mul(512)
        .ok_or_else(|| Error::invalid("partition size overflow"))?;
    let mut source = File::open(path).at(path)?;
    source.seek(SeekFrom::Start(start)).at(path)?;
    let (digest, bytes) = hash_reader(source.take(length)).at(path)?;
    ensure(bytes == length, || {
        format!(
            "{} is truncated: hashed {bytes} of {length} bytes",
            path.display()
        )
    })?;
    Ok(digest)
}

fn hash_reader(mut source: impl Read) -> std::io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    let mut bytes = 0;
    loop {
        let read = source.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        bytes += read as u64;
    }
    Ok((hex(&hasher.finalize()), bytes))
}

/// A directory removed (recursively) when dropped.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Create a new, private directory inside `parent`.
    pub fn new_in(parent: &Path, prefix: &str) -> Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(parent).at(parent)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for _ in 0..16 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("{prefix}{}-{nanos}-{n}", std::process::id()));
            #[cfg(unix)]
            let builder = {
                let mut builder = fs::DirBuilder::new();
                builder.mode(0o700);
                builder
            };
            #[cfg(not(unix))]
            let builder = fs::DirBuilder::new();
            match builder.create(&path) {
                Ok(()) => return Ok(TempDir { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).at(&path),
            }
        }
        Err(Error::invalid(format!(
            "cannot create a temporary directory in {}",
            parent.display()
        )))
    }

    pub fn new(prefix: &str) -> Result<Self> {
        Self::new_in(&std::env::temp_dir(), prefix)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Best effort: a failed cleanup must not mask the original result.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Copy `sectors` 512-byte sectors starting at `first` from `image` to `output`,
/// leaving all-zero chunks as holes so throwaway filesystem copies stay sparse.
/// Publish the output only after the entire range has been copied.
pub fn copy_sectors(image: &Path, first: u64, sectors: u64, output: &Path) -> Result<()> {
    let start = first
        .checked_mul(512)
        .ok_or_else(|| Error::invalid("partition offset overflow"))?;
    let mut remaining = sectors
        .checked_mul(512)
        .ok_or_else(|| Error::invalid("partition size overflow"))?;
    let mut source = File::open(image).at(image)?;
    source.seek(SeekFrom::Start(start)).at(image)?;
    let staging = TempDir::new_in(output_parent(output), ".sectors-")?;
    let staged = staging.path().join("file");
    let mut target = File::create(&staged).at(&staged)?;
    let total = remaining;
    let mut buffer = vec![0; CHUNK];
    while remaining > 0 {
        let want = usize::try_from(remaining.min(CHUNK as u64))
            .map_err(|_| Error::invalid("chunk size overflow"))?;
        source.read_exact(&mut buffer[..want]).at(image)?;
        if buffer[..want].iter().all(|&b| b == 0) {
            target.seek(SeekFrom::Current(want as i64)).at(output)?;
        } else {
            target.write_all(&buffer[..want]).at(output)?;
        }
        remaining -= want as u64;
    }
    target.set_len(total).at(output)?;
    drop(target);
    drop(source);
    fs::rename(&staged, output).at(output)
}

/// Copy `len` bytes from `source` at `from` into the existing `target` at `to`.
pub fn copy_range(source: &Path, from: u64, len: u64, target: &Path, to: u64) -> Result<()> {
    let mut input = File::open(source).at(source)?;
    input.seek(SeekFrom::Start(from)).at(source)?;
    let mut output = fs::OpenOptions::new().write(true).open(target).at(target)?;
    output.seek(SeekFrom::Start(to)).at(target)?;
    let copied = std::io::copy(&mut input.take(len), &mut output).at(target)?;
    if copied != len {
        return Err(Error::invalid(format!(
            "{} is truncated: copied {copied} of {len} bytes",
            source.display()
        )));
    }
    Ok(())
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).at(path)
}

/// Check whether a path is occupied, including by a dangling symlink.
pub fn path_occupied(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).at(path),
    }
}

/// Publish a completed directory on the same filesystem without clobbering.
pub(crate) fn publish_directory(staged: &Path, destination: &Path) -> Result<()> {
    crate::process::Cmd::new("mv")
        .args([
            "--no-copy",
            "--no-target-directory",
            "--update=none-fail",
            "--",
        ])
        .arg(staged)
        .arg(destination)
        .run()
}

pub fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).at(path)
}

pub fn write(path: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    fs::write(path, data).at(path)
}

/// Publish a complete replacement by renaming a staged file on the same filesystem.
pub fn replace_file(path: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    let staging = TempDir::new_in(output_parent(path), ".replace-")?;
    let staged = staging.path().join("file");
    write(&staged, data)?;
    fs::rename(&staged, path).at(path)
}

fn output_parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// Copy a directory tree into `to` (merging), following symlinks so the copy
/// holds regular files and directories only. Dangling links and directory
/// cycles are errors.
pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    copy_directory(from, to, &mut Vec::new())
}

fn copy_directory(from: &Path, to: &Path, ancestors: &mut Vec<PathBuf>) -> Result<()> {
    let canonical = fs::canonicalize(from).at(from)?;
    if ancestors.contains(&canonical) {
        return Err(Error::invalid(format!(
            "directory cycle at {}",
            from.display()
        )));
    }
    ancestors.push(canonical);
    fs::create_dir_all(to).at(to)?;
    for entry in fs::read_dir(from).at(from)? {
        let entry = entry.at(from)?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        let kind = fs::metadata(&source).at(&source)?.file_type();
        if kind.is_dir() {
            copy_directory(&source, &target, ancestors)?;
        } else if kind.is_file() {
            fs::copy(&source, &target).at(&source)?;
        } else {
            return Err(Error::invalid(format!(
                "unexpected non-regular file {}",
                source.display()
            )));
        }
    }
    ancestors.pop();
    Ok(())
}

/// All paths below `root`, sorted, relative to `root`.
pub fn walk(root: &Path) -> Result<Vec<PathBuf>> {
    fn visit(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        for entry in fs::read_dir(dir).at(dir)? {
            let path = entry.at(dir)?.path();
            let relative = path
                .strip_prefix(root)
                .map_err(|_| Error::invalid("path escaped walk root"))?
                .to_path_buf();
            let is_dir = fs::symlink_metadata(&path).at(&path)?.is_dir();
            out.push(relative);
            if is_dir {
                visit(root, &path, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    visit(root, root, &mut out)?;
    out.sort();
    Ok(out)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn directory_publication_preserves_an_empty_destination_created_first() -> Result<()> {
        let dir = TempDir::new("tillyos-publish-")?;
        let stage = dir.path().join("staged");
        let destination = dir.path().join("destination");
        fs::create_dir(&stage).at(&stage)?;
        fs::create_dir(&destination).at(&destination)?;
        write(&stage.join("artifact"), b"complete")?;

        assert!(publish_directory(&stage, &destination).is_err());
        assert_eq!(fs::read_dir(&destination).at(&destination)?.count(), 0);
        assert_eq!(read(&stage.join("artifact"))?, b"complete");
        fs::remove_dir(&destination).at(&destination)?;
        publish_directory(&stage, &destination)?;
        assert_eq!(read(&destination.join("artifact"))?, b"complete");
        assert!(!stage.exists());
        Ok(())
    }

    #[test]
    fn copy_tree_follows_directory_aliases_and_reports_cycles() -> Result<()> {
        let dir = TempDir::new("tillyos-copy-tree-")?;
        let source = dir.path().join("source");
        let child = source.join("child");
        let target = dir.path().join("target");
        fs::create_dir_all(&child).at(&child)?;
        write(&child.join("file"), b"contents")?;
        symlink("child", source.join("alias")).at(&source)?;
        copy_tree(&source, &target)?;
        assert_eq!(read(&target.join("alias/file"))?, b"contents");
        assert_eq!(read(&target.join("child/file"))?, b"contents");

        symlink("..", child.join("parent")).at(&child)?;
        let error = copy_tree(&source, &target)
            .err()
            .ok_or_else(|| Error::invalid("directory cycle accepted"))?;
        assert!(error.to_string().contains("directory cycle"), "{error}");
        assert!(!target.join("child/parent").exists());
        assert!(!target.join("alias/parent").exists());
        Ok(())
    }

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_requires_regular_files_before_opening_them() -> Result<()> {
        let dir = TempDir::new("tillyos-hash-")?;
        let fifo = dir.path().join("fifo");
        crate::process::Cmd::new("mkfifo").arg(&fifo).run()?;
        for path in [dir.path(), fifo.as_path()] {
            let error = sha256_file(path)
                .err()
                .ok_or_else(|| Error::invalid("non-regular file was hashed"))?;
            assert!(
                error.to_string().contains("expected a regular file"),
                "{error}"
            );
        }
        let input = dir.path().join("input");
        let alias = dir.path().join("alias");
        write(&input, b"fixture")?;
        symlink(&input, &alias).at(&alias)?;
        assert_eq!(sha256_file(&alias)?, sha256_bytes(b"fixture"));
        Ok(())
    }

    #[test]
    fn temp_dir_is_private_and_removed_on_drop() -> Result<()> {
        let path = {
            let dir = TempDir::new("tillyos-test-")?;
            let mode = fs::metadata(dir.path())
                .at(dir.path())?
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0);
            write(&dir.path().join("file"), b"x")?;
            dir.path().to_path_buf()
        };
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn copy_sectors_keeps_data_and_size() -> Result<()> {
        let dir = TempDir::new("tillyos-test-")?;
        let image = dir.path().join("image");
        let mut data = vec![0u8; 4 * 512];
        data[2 * 512] = 7;
        write(&image, &data)?;
        let out = dir.path().join("out");
        copy_sectors(&image, 1, 2, &out)?;
        let copied = read(&out)?;
        assert_eq!(copied.len(), 1024);
        assert_eq!(copied[512], 7);
        assert_eq!(sha256_sectors(&image, 1, 2)?, sha256_bytes(&copied));
        assert!(sha256_sectors(&image, 3, 2).is_err());
        assert!(copy_sectors(&image, 3, 2, &out).is_err());
        assert_eq!(read(&out)?, copied);
        let missing = dir.path().join("missing");
        assert!(copy_sectors(&image, 3, 2, &missing).is_err());
        assert!(!missing.exists());
        Ok(())
    }

    #[test]
    fn replace_file_publishes_complete_data_and_cleans_failed_staging() -> Result<()> {
        let dir = TempDir::new("tillyos-replace-")?;
        let path = dir.path().join("lock");
        replace_file(&path, b"original")?;
        let mut original = File::open(&path).at(&path)?;
        replace_file(&path, b"replacement")?;
        let mut contents = Vec::new();
        original.read_to_end(&mut contents).at(&path)?;
        assert_eq!(contents, b"original");
        assert_eq!(read(&path)?, b"replacement");
        let occupied = dir.path().join("occupied");
        fs::create_dir(&occupied).at(&occupied)?;
        assert!(replace_file(&occupied, b"cannot publish").is_err());
        assert!(occupied.is_dir());
        assert_eq!(fs::read_dir(dir.path()).at(dir.path())?.count(), 2);
        Ok(())
    }
}
