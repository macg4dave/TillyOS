use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, path_occupied, read_text, sha256_file, walk};
use tillyos::process::Cmd;

pub(crate) const HELP: &str = "Usage:
  tillyos package build [core]
  tillyos package archive <packages> <output> <signing-key> [published-url]
  tillyos package archive-current <packages> <published-url>
  tillyos package kernel-stage <packages> <output>
  tillyos package kernel-check-release
  tillyos package kernel-check-dkms <bundle> <abi>
  tillyos package shellmate <resolve | build OUTPUT>
  tillyos package games download OUTPUT
  tillyos package test <kernel-apt | <apps | branding | shellmate> PACKAGES>";

pub(crate) fn dispatch(args: &[&str], root: impl FnOnce() -> Result<PathBuf>) -> Result<String> {
    match args {
        ["build"] => build(&root()?, false),
        ["build", "core"] => build(&root()?, true),
        ["archive", packages, output, key] => {
            archive(Path::new(packages), Path::new(output), key, "", None)
        }
        ["archive", packages, output, key, published] => {
            archive(Path::new(packages), Path::new(output), key, published, None)
        }
        ["archive-current", packages, published] => {
            Ok(archive_current(Path::new(packages), published)?.to_string())
        }
        ["kernel-stage", packages, out] => {
            kernel_stage(&root()?, Path::new(packages), Path::new(out))
        }
        ["kernel-check-release"] => crate::kernel_release::check_release(&root()?),
        ["kernel-check-dkms", bundle, abi] => {
            crate::kernel_release::check_dkms(Path::new(bundle), abi)
        }
        ["shellmate", rest @ ..] => crate::shellmate::run(&root()?, rest),
        ["games", rest @ ..] => crate::games::run(rest),
        _ => Err(Error::invalid(HELP)),
    }
}

fn build(root: &Path, core: bool) -> Result<String> {
    let uid = Cmd::new("id").arg("-u").text()?;
    let work = std::env::temp_dir().join(format!("tillyos-package-build-{}", uid.trim()));
    fs::create_dir_all(&work).at(&work)?;
    ensure(!fs::symlink_metadata(&work).at(&work)?.is_symlink(), || {
        format!("Unsafe package build directory {}", work.display())
    })?;
    let lock = work.join("build.lock");
    let _job = BuildLock::new(lock)?;
    let source = work.join("source");
    if path_occupied(&source)? {
        fs::remove_dir_all(&source).at(&source)?;
    }
    fs::create_dir(&source).at(&source)?;
    let build = root.join("build");
    fs::create_dir_all(&build).at(&build)?;
    let git = || Cmd::new("git").args(["-c", "safe.directory=*"]).cwd(root);
    let list = git()
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--deduplicate",
        ])
        .text()?;
    let index = git().args(["ls-files", "-z", "--stage"]).text()?;
    let executable: BTreeSet<_> = index
        .split_terminator('\0')
        .filter_map(|line| {
            let (metadata, path) = line.split_once('\t')?;
            metadata.starts_with("100755 ").then_some(path)
        })
        .collect();
    for file in list.split_terminator('\0') {
        let from = root.join(file);
        let to = source.join(file);
        let metadata = match fs::symlink_metadata(&from) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error).at(&from),
        };
        let parent = to
            .parent()
            .ok_or_else(|| Error::invalid("Missing build file parent"))?;
        fs::create_dir_all(parent).at(parent)?;
        if metadata.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&from).at(&from)?, &to).at(&to)?;
        } else if metadata.is_file() {
            fs::copy(&from, &to).at(&to)?;
            let mode = if executable.contains(file) {
                0o755
            } else {
                0o644
            };
            fs::set_permissions(&to, fs::Permissions::from_mode(mode)).at(&to)?;
        }
    }
    std::os::unix::fs::symlink(&build, source.join("build")).at(&build)?;
    let host = Cmd::new("rustc").args(["--print", "host-tuple"]).text()?;
    let mut fetch = Cmd::new("cargo")
        .args(["fetch", "--locked", "--target", host.trim()])
        .cwd(&source);
    if let Some(arch) = std::env::var_os("PACKAGE_ARCH").filter(|arch| !arch.is_empty()) {
        let dpkg_arch = |field: &str| {
            Cmd::new("dpkg-architecture")
                .arg("-a")
                .arg(&arch)
                .arg(field)
                .text()
        };
        let cpu = dpkg_arch("-qDEB_HOST_GNU_CPU")?;
        let system = dpkg_arch("-qDEB_HOST_GNU_SYSTEM")?;
        fetch = fetch
            .arg("--target")
            .arg(format!("{}-unknown-{}", cpu.trim(), system.trim()));
    }
    fetch.stream()?;
    Cmd::new("make").arg("packages").cwd(&source).stream()?;
    if !core {
        Cmd::new("make")
            .args(["apps-packages", "shellmate-package", "games-package"])
            .cwd(&source)
            .stream()?;
    }
    Ok(format!("Built Debian packages under {}", build.display()))
}

struct BuildLock(PathBuf);

impl BuildLock {
    fn new(path: PathBuf) -> Result<Self> {
        fs::create_dir(&path).at(&path)?;
        Ok(Self(path))
    }
}

impl Drop for BuildLock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

fn debs(directory: &Path) -> Result<Vec<PathBuf>> {
    let mut files = fs::read_dir(directory)
        .at(directory)?
        .map(|entry| entry.map(|entry| entry.path()).at(directory))
        .collect::<Result<Vec<_>>>()?;
    files.retain(|file| file.extension().is_some_and(|ext| ext == "deb") && file.is_file());
    files.sort();
    ensure(!files.is_empty(), || {
        format!("No .deb files in {}", directory.display())
    })?;
    Ok(files)
}

pub(crate) fn field(file: &Path, field: &str) -> Result<String> {
    Ok(Cmd::new("dpkg-deb")
        .args(["-f"])
        .arg(file)
        .arg(field)
        .text()?
        .trim_end()
        .into())
}

fn kernel_stage(root: &Path, packages: &Path, output: &Path) -> Result<String> {
    use tillyos::fetch::{Curl, Fetch};
    use tillyos::repo::Repo;

    let repo = Repo::new(root);
    let lock = repo.kernel_lock()?;
    let dvd = tillyos::repo::load_json::<tillyos::repo::DvdLock>(&repo.dvd_packages_lock_path())?;
    let common = lock
        .abi
        .strip_suffix("-arm64")
        .ok_or_else(|| Error::invalid("Expected ARM64 kernel ABI"))?;
    let release =
        tillyos::packages::changelog_version(&read_text(&root.join("debian/changelog"))?)?;
    let version = release.rsplit(':').next().unwrap_or(&release);
    let names = [
        format!("linux-base-{}", lock.abi),
        format!("linux-binary-{}", lock.abi),
        format!("linux-image-{}", lock.abi),
        format!("linux-modules-{}", lock.abi),
        format!("linux-headers-{}", lock.abi),
        format!("linux-headers-{common}-common"),
        format!("linux-kbuild-{common}"),
    ];
    let meta = format!("tillyos-kernel-magneton_{version}_arm64.deb");
    let archive_package = format!("tillyos-archive_{version}_all.deb");
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    ensure(!path_occupied(output)?, || {
        format!("{} already exists", output.display())
    })?;
    let stage = TempDir::new_in(parent, ".kernel-stage-")?;
    for file in [&meta, &archive_package] {
        let source = packages.join(file);
        fs::copy(&source, stage.path().join(file)).at(&source)?;
    }
    let package = stage.path().join(meta);
    let dependencies = field(&package, "Depends")?;
    for name in [&names[2], &names[3], &names[4], &names[6]] {
        ensure(
            dependencies
                .split(',')
                .any(|entry| entry.trim() == format!("{name} (= {})", lock.version)),
            || format!("Metapackage and kernel lock disagree for {name}"),
        )?;
    }
    let contents = TempDir::new("tillyos-kernel-meta-")?;
    Cmd::new("dpkg-deb")
        .arg("-x")
        .arg(package)
        .arg(contents.path())
        .run()?;
    let dkms = contents.path().join("usr/share/tillyos/dkms");
    let mut configs = 0;
    for path in walk(&dkms)?
        .into_iter()
        .filter(|path| path.file_name().is_some_and(|name| name == "dkms.conf"))
    {
        let path = dkms.join(path);
        let text = read_text(&path)?;
        let pattern = text
            .lines()
            .find_map(|line| {
                line.strip_prefix("BUILD_EXCLUSIVE_KERNEL=\"")?
                    .strip_suffix('"')
            })
            .filter(|pattern| !pattern.is_empty())
            .ok_or_else(|| Error::invalid(format!("{} has no ABI pattern", path.display())))?;
        Cmd::new("grep")
            .args(["-Eq", "--", pattern])
            .stdin(format!("{}\n", lock.abi).into_bytes())
            .run()
            .map_err(|error| {
                Error::invalid(format!(
                    "{} does not cover {}: {error}",
                    path.display(),
                    lock.abi
                ))
            })?;
        configs += 1;
    }
    ensure(configs > 0, || {
        "The kernel metapackage contains no DKMS configurations".into()
    })?;
    for name in names {
        let matching: Vec<_> = dvd
            .packages
            .iter()
            .filter(|entry| entry.package == name && entry.version == lock.version)
            .collect();
        let [entry] = matching.as_slice() else {
            return Err(Error::invalid(format!(
                "Missing or duplicate locked kernel package {name}"
            )));
        };
        let filename = entry.file_name()?;
        let dest = stage.path().join(filename);
        let cached =
            std::env::var_os("KERNEL_PACKAGE_CACHE").map(|path| PathBuf::from(path).join(filename));
        if let Some(cached) = cached.filter(|file| file.is_file()) {
            fs::copy(&cached, &dest).at(&cached)?;
        } else {
            Curl.fetch(
                &format!("{}/{}", dvd.base_url.trim_end_matches('/'), entry.filename),
                &dest,
            )?;
        }
        ensure(
            sha256_file(&dest)? == entry.sha256
                && field(&dest, "Package")? == name
                && field(&dest, "Version")? == lock.version,
            || format!("Locked kernel package did not verify: {filename}"),
        )?;
    }
    let mut sums = String::new();
    for path in debs(stage.path())? {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::invalid("Invalid package filename"))?;
        sums.push_str(&format!("{}  {name}\n", sha256_file(&path)?));
    }
    tillyos::fsutil::write(&stage.path().join("SHA256SUMS"), sums)?;
    fs::rename(stage.path(), output).at(output)?;
    Ok(format!("Staged {} in {}", lock.abi, output.display()))
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Published<'a> {
    name: &'a str,
    version: &'a str,
    file: &'a str,
    sha256: &'a str,
}

fn index(text: &str) -> Result<BTreeSet<Published<'_>>> {
    let mut result = BTreeSet::new();
    for stanza in text
        .split("\n\n")
        .filter(|stanza| !stanza.trim().is_empty())
    {
        let fields: BTreeMap<_, _> = stanza
            .lines()
            .filter_map(|line| line.split_once(": "))
            .collect();
        let get = |key| {
            fields
                .get(key)
                .copied()
                .ok_or_else(|| Error::invalid(format!("Missing {key} in published APT index")))
        };
        let file = get("Filename")?;
        ensure(
            file.strip_prefix("pool/main/").is_some_and(|name| {
                crate::magneton::safe_token(name, b".+_~-") && name.ends_with(".deb")
            }),
            || format!("Unexpected published package path {file}"),
        )?;
        let sha256 = get("SHA256")?;
        ensure(crate::images::checksum(sha256), || {
            format!("Invalid checksum for {file}")
        })?;
        result.insert(Published {
            name: get("Package")?,
            version: get("Version")?,
            file,
            sha256,
        });
    }
    Ok(result)
}

fn package_identity(package: &Path, work: &Path) -> Result<BTreeMap<PathBuf, String>> {
    let temporary = TempDir::new_in(work, "identity-")?;
    Cmd::new("dpkg-deb")
        .arg("--control")
        .arg(package)
        .arg(temporary.path())
        .run()?;
    walk(temporary.path())?
        .into_iter()
        .filter(|path| temporary.path().join(path).is_file())
        .map(|path| Ok((path.clone(), sha256_file(&temporary.path().join(path))?)))
        .collect()
}

pub(crate) fn archive_current(packages: &Path, published: &str) -> Result<bool> {
    let work = TempDir::new("tillyos-apt-index-")?;
    let current = published_index(published.trim_end_matches('/'), work.path())?;
    let indexed = index(&current)?;
    for package in debs(packages)? {
        let name = field(&package, "Package")?;
        let version = field(&package, "Version")?;
        if !indexed
            .iter()
            .any(|entry| entry.name == name && entry.version == version)
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn published_index(published: &str, work: &Path) -> Result<String> {
    if let Some(local) = published.strip_prefix("file://").map(Path::new) {
        ensure(local.is_absolute(), || {
            "A local archive URL must use an absolute path".into()
        })?;
        return read_text(&local.join("dists/trixie/main/binary-arm64/Packages"));
    }
    if published.is_empty() {
        return Ok(String::new());
    }
    let fresh = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let url = format!("{published}/dists/trixie/main/binary-arm64/Packages?{fresh}");
    tillyos::fetch::require_https(&url)?;
    let downloaded = work.join("Packages");
    let status = Cmd::new("curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--max-time",
            "60",
            "-H",
            "Cache-Control: no-cache",
            "--output",
        ])
        .arg(&downloaded)
        .args(["--write-out", "%{http_code}", &url])
        .text()?;
    read_published_index(&downloaded, &url, status.trim())
}

fn read_published_index(downloaded: &Path, url: &str, status: &str) -> Result<String> {
    ensure(status == "200", || {
        format!("Could not read the published APT index at {url}: HTTP {status}")
    })?;
    let text = read_text(downloaded)?;
    ensure(!text.trim().is_empty(), || {
        format!("The published APT index at {url} is empty")
    })?;
    Ok(text)
}

#[test]
fn rejects_missing_or_empty_remote_archive_index() -> Result<()> {
    let work = TempDir::new("tillyos-empty-index-")?;
    let downloaded = work.path().join("Packages");
    let url = "https://example.com/dists/trixie/main/binary-arm64/Packages";
    tillyos::fsutil::write(&downloaded, "")?;
    assert!(
        read_published_index(&downloaded, url, "404")
            .is_err_and(|error| error.to_string().contains("HTTP 404"))
    );
    assert!(
        read_published_index(&downloaded, url, "200")
            .is_err_and(|error| error.to_string().contains("is empty"))
    );
    tillyos::fsutil::write(&downloaded, "Package: tillyos-settings\n")?;
    assert_eq!(
        read_published_index(&downloaded, url, "200")?,
        "Package: tillyos-settings\n"
    );
    Ok(())
}

pub(crate) fn archive(
    packages: &Path,
    output: &Path,
    key: &str,
    published: &str,
    home: Option<&Path>,
) -> Result<String> {
    use tillyos::fetch::{Curl, Fetch};
    ensure(!path_occupied(output)?, || {
        format!("{} already exists", output.display())
    })?;
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = TempDir::new_in(parent, ".apt-archive-")?;
    let work = TempDir::new_in(parent, ".apt-archive-work-")?;
    let out = stage.path();
    let pool = out.join("pool/main");
    fs::create_dir_all(&pool).at(&pool)?;
    let published = published.trim_end_matches('/');
    let local = published.strip_prefix("file://").map(Path::new);
    let current = published_index(published, work.path())?;
    let indexed = index(&current)?;
    let dropped: BTreeSet<_> = std::env::var("DROP")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut replaced = BTreeSet::new();
    let fetch_old = |entry: &Published<'_>, dest: &Path| -> Result<()> {
        if let Some(local) = local {
            let source = local.join(entry.file);
            fs::copy(&source, dest).at(&source)?;
        } else {
            Curl.fetch(&format!("{published}/{}", entry.file), dest)?;
        }
        ensure(sha256_file(dest)? == entry.sha256, || {
            format!("Published index checksum differs for {}", entry.file)
        })
    };
    for file in debs(packages)? {
        let name = field(&file, "Package")?;
        let version = field(&file, "Version")?;
        let target = pool.join(
            file.file_name()
                .ok_or_else(|| Error::invalid("Missing package filename"))?,
        );
        for old in indexed.iter().filter(|old| old.name == name) {
            let (code, stderr) = Cmd::new("dpkg")
                .args(["--compare-versions", &version, "lt", old.version])
                .probe()?;
            ensure(code == 1, || {
                if code == 0 {
                    format!("{name} {version} is older than {}", old.version)
                } else {
                    stderr
                }
            })?;
        }
        if let Some(old) = indexed
            .iter()
            .find(|old| old.name == name && old.version == version)
        {
            fetch_old(old, &target)?;
            ensure(
                package_identity(&file, work.path())? == package_identity(&target, work.path())?,
                || {
                    format!(
                        "{name} {version} differs from the published package. Increase the package version."
                    )
                },
            )?;
            println!("unchanged: {name} {version}");
        } else {
            fs::copy(&file, &target).at(&target)?;
            println!("new: {name} {version}");
        }
        replaced.insert(name);
    }
    for entry in &indexed {
        if !replaced.contains(entry.name) && !dropped.contains(entry.name) {
            fetch_old(entry, &out.join(entry.file))?;
        }
    }
    let directory = out.join("dists/trixie/main/binary-arm64");
    fs::create_dir_all(&directory).at(&directory)?;
    let packages = directory.join("Packages");
    Cmd::new("apt-ftparchive")
        .args(["--arch", "arm64", "packages", "pool/main"])
        .cwd(out)
        .env("LC_ALL", "C")
        .stdout_to(&packages)?;
    Cmd::new("gzip").arg("-9nk").arg(&packages).run()?;
    Cmd::new("xz").arg("-k").arg(&packages).run()?;
    let release = out.join("dists/trixie/Release");
    let release_temp = work.path().join("Release");
    let mut generate = Cmd::new("apt-ftparchive").cwd(out).env("LC_ALL", "C");
    for (field, value) in [
        ("Origin", "TillyOS"),
        ("Label", "TillyOS"),
        ("Suite", "trixie"),
        ("Codename", "trixie"),
        ("Architectures", "arm64"),
        ("Components", "main"),
        ("Description", "TillyOS packages"),
    ] {
        generate = generate
            .arg("-o")
            .arg(format!("APT::FTPArchive::Release::{field}={value}"));
    }
    generate
        .args(["release", "dists/trixie"])
        .stdout_to(&release_temp)?;
    fs::rename(&release_temp, &release).at(&release)?;
    let gpg = || {
        let command = Cmd::new("gpg").arg("--batch");
        match home {
            Some(home) => command.arg("--homedir").arg(home),
            None => command,
        }
    };
    let sign = || gpg().args(["--yes", "--local-user", key, "--digest-algo", "SHA512"]);
    sign()
        .args(["--clearsign", "-o"])
        .arg(out.join("dists/trixie/InRelease"))
        .arg(&release)
        .run()?;
    sign()
        .args(["--armor", "--detach-sign", "-o"])
        .arg(out.join("dists/trixie/Release.gpg"))
        .arg(&release)
        .run()?;
    let public = gpg().args(["--armor", "--export", key]).output()?;
    ensure(!public.is_empty(), || {
        "No public key for the signing key".into()
    })?;
    tillyos::fsutil::write(&out.join("tillyos-archive-keyring.asc"), public)?;
    tillyos::fsutil::write(&out.join(".nojekyll"), [])?;
    fs::set_permissions(out, fs::Permissions::from_mode(0o755)).at(out)?;
    fs::rename(out, output).at(output)?;
    Ok(format!("Signed trixie archive at {}", output.display()))
}
