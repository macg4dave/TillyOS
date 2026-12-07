//! DVD media: the installer with a Debian package archive in its second
//! partition, so a default installation needs no network.
//!
//! Debian's `cdrom` installer flavour installs from any medium mounted at
//! `/cdrom` that carries `.disk/info`: debootstrap takes the base system from
//! it, apt-setup adds it to the target with `apt-cdrom` (Debian's
//! base-installer makes APT trust installation media) and anna loads the
//! installer components from its pool. The installer uses no network mirror
//! (preseed.cfg); a finish-install hook gives the installed system Debian's
//! archive and security updates.
//!
//! `pin` resolves what a default installation installs with Debian's APT
//! against the archive-signed trixie and trixie-backports indexes and records
//! every file with its hash in `dvd-packages.lock.json`. `stage` downloads the
//! pinned files, writes the archive indexes and packs an ISO 9660 image.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result, ensure};
use crate::fetch::{self, Fetch};
use crate::fsutil::{TempDir, read_text, sha256_file, write};
use crate::pin::{self, ARCHIVE_KEYRING, MIRROR, Stanza};
use crate::policy::{DVD_PACKAGES, DVD_VOLUME_ID, SOURCE_DATE_EPOCH};
use crate::process::Cmd;
use crate::repo::{DvdLock, KernelLock, PackageLock, PoolFile, Repo};

/// The suite the medium installs (and names itself after).
pub const SUITE: &str = "trixie";
/// Suites the pins come from: the kernel and graphics stack use backports.
const SUITES: [&str; 2] = ["trixie", "trixie-backports"];
const COMPONENTS: [&str; 3] = ["main", "contrib", "non-free-firmware"];
const UDEB_INDEX: &str = "main/debian-installer/binary-arm64/Packages.xz";
/// Base priorities: debootstrap installs required and important, tasksel's
/// "standard system utilities" task installs standard.
const BASE_PRIORITIES: [&str; 3] = ["required", "important", "standard"];
/// Third-party repositories of `tillyos-apps-extra` (apps/repos): name, URI,
/// suite (component `main`) and the vendor's signing key. Their applications
/// go on the medium too, from the signed index the pin verified.
pub const VENDORS: [(&str, &str, &str, &str); 2] = [
    (
        "google-chrome",
        "https://dl.google.com/linux/chrome-stable/deb/",
        "stable",
        "apps/keys/google-chrome.asc",
    ),
    (
        "vscode",
        "https://packages.microsoft.com/repos/code/",
        "stable",
        "apps/keys/microsoft.asc",
    ),
];
/// Firmware is pinned separately. The installer skips the package-usage survey.
const EXCLUDED: [&str; 2] = ["firmware-mediatek", "popularity-contest"];

/// Resolve and pin the DVD archive. Needs the network and Debian's APT.
pub fn pin(repo: &Repo, fetch: &dyn Fetch) -> Result<DvdLock> {
    let work = TempDir::new("tillyos-pin-dvd-")?;
    let apt = Apt::new(work.path(), repo)?;
    note("updating Debian's package lists");
    apt.run("apt-get", &["update", "-q"])?;

    let mut wanted: BTreeSet<String> = BTreeSet::new();
    // Roots come from the stable suite and the vendors only: a package only
    // backports has (such as a newer openssh-common) must not be chosen, the
    // package preferences select backports for the kernel and graphics stack.
    let mut available = BTreeMap::new();
    for entry in fs::read_dir(apt.lists()).at(&apt.lists())? {
        let path = entry.at(&apt.lists())?.path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        if file.ends_with("_binary-arm64_Packages") && !file.contains("-backports_") {
            available.extend(pin::parse_packages(&read_text(&path)?));
        }
    }
    ensure(!available.is_empty(), || {
        "APT downloaded no package index".into()
    })?;
    for stanza in available.values() {
        if stanza
            .get("Priority")
            .is_some_and(|p| BASE_PRIORITIES.contains(&p.as_str()))
        {
            wanted.insert(stanza["Package"].clone());
        }
    }
    wanted.extend(DVD_PACKAGES.iter().map(|name| (*name).to_owned()));
    let local = local_packages(repo)?;
    // The app collections are made of recommendations: put every available
    // one on the medium, so the default selection installs offline.
    for deb in &local {
        let recommends = Cmd::new("dpkg-deb")
            .arg("--field")
            .arg(deb)
            .arg("Recommends")
            .text()?;
        wanted.extend(
            recommended(&recommends)
                .into_iter()
                .filter(|name| available.contains_key(name)),
        );
    }
    // Every root is on the medium with its Debian dependencies, but not their
    // recommendations (other languages, server software).
    let local_args: Vec<String> = local
        .iter()
        .map(|deb| deb.to_string_lossy().into_owned())
        .collect();
    let mut args: Vec<String> = vec!["install".into(), "-s".into(), "-q".into()];
    args.extend(wanted);
    args.extend(local_args.iter().cloned());
    let mut chosen: BTreeSet<(String, String)> = installs(&apt.text_owned("apt-get", &args)?)
        .into_iter()
        .collect();
    ensure(!chosen.is_empty(), || "APT selected no packages".into())?;
    // The installer takes packages only from the medium, and tasksel installs
    // with recommendations, all the way down (kde-standard's plasma-nm,
    // plasma-desktop's kio-extras, sddm's theme). Resolve each offered desktop
    // as an online installation would, with TillyOS, so the medium carries
    // the same desktop Debian's archive installs. Each desktop is resolved
    // on its own: the three together could conflict.
    note(format!(
        "resolved {} base and TillyOS packages",
        chosen.len()
    ));
    for desktop in DESKTOP_TASKS {
        let mut args: Vec<String> = ["install", "-s", "-q", "-o", "APT::Install-Recommends=true"]
            .map(str::to_owned)
            .to_vec();
        args.extend(DESKTOP_COMPANIONS.iter().map(|name| (*name).to_owned()));
        args.push(desktop.to_owned());
        args.extend(local_args.iter().cloned());
        note(format!("resolving {desktop} with recommendations"));
        let simulated = apt.text_owned("apt-get", &args).map_err(|error| {
            Error::invalid(format!(
                "APT cannot install {desktop} with recommendations: {error}"
            ))
        })?;
        chosen.extend(installs(&simulated));
    }
    let chosen: Vec<(String, String)> = chosen.into_iter().collect();

    let mut show: Vec<String> = vec!["show".into()];
    show.extend(
        chosen
            .iter()
            .map(|(name, version)| format!("{name}={version}")),
    );
    let records = all_stanzas(&apt.text_owned("apt-cache", &show)?);
    // Which (package, version) each vendor index offers: their Filenames are
    // relative to the vendor's URI, not Debian's.
    let mut vendor_files: BTreeMap<(String, String), &str> = BTreeMap::new();
    for (name, uri, _, _) in VENDORS {
        let prefix = list_prefix(uri);
        let mut found = false;
        for entry in fs::read_dir(apt.lists()).at(&apt.lists())? {
            let path = entry.at(&apt.lists())?.path();
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            if file.starts_with(&prefix) && file.ends_with("_Packages") {
                found = true;
                for stanza in all_stanzas(&read_text(&path)?) {
                    vendor_files.insert(
                        (
                            stanza["Package"].clone(),
                            stanza.get("Version").cloned().unwrap_or_default(),
                        ),
                        uri,
                    );
                }
            }
        }
        ensure(found, || format!("APT downloaded no {name} package index"))?;
    }
    let mut packages = Vec::new();
    for (name, version) in &chosen {
        let stanza = records
            .iter()
            .find(|s| s.get("Package") == Some(name) && s.get("Version") == Some(version))
            .ok_or_else(|| Error::invalid(format!("APT has no record for {name} {version}")))?;
        let mut file = pool_file(stanza)?;
        file.base_url = vendor_files
            .get(&(name.clone(), version.clone()))
            .map(|uri| (*uri).to_owned());
        packages.push(file);
    }

    let mut inrelease_sha256 = BTreeMap::new();
    for suite in SUITES {
        let file = apt
            .lists()
            .join(format!("deb.debian.org_debian_dists_{suite}_InRelease"));
        inrelease_sha256.insert(suite.to_owned(), sha256_file(&file)?);
    }
    for (name, uri, suite, _) in VENDORS {
        let base = apt
            .lists()
            .join(format!("{}dists_{suite}_", list_prefix(uri)));
        let release = [
            format!("{}InRelease", base.display()),
            format!("{}Release", base.display()),
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .ok_or_else(|| Error::invalid(format!("APT downloaded no {name} Release")))?;
        inrelease_sha256.insert(name.to_owned(), sha256_file(&release)?);
    }
    let udebs = pin_udebs(work.path(), &inrelease_sha256[SUITE], fetch)?;
    Ok(DvdLock {
        base_url: MIRROR.to_owned(),
        inrelease_sha256,
        packages,
        udebs,
    })
}

/// `(name, version)` of every package `apt-get install -s` would install
/// from the archive (local `.deb` files are left out).
fn installs(simulated: &str) -> Vec<(String, String)> {
    let mut chosen: Vec<(String, String)> = simulated
        .lines()
        .filter_map(|line| line.strip_prefix("Inst "))
        .filter(|rest| !rest.contains(" local-deb "))
        .filter_map(|rest| {
            let (name, rest) = rest.split_once(" (")?;
            let version = rest.split_whitespace().next()?;
            Some((name.to_owned(), version.to_owned()))
        })
        .filter(|(name, _)| !EXCLUDED.contains(&name.as_str()))
        .collect();
    chosen.sort();
    chosen.dedup();
    chosen
}

/// APT's list file name prefix for a repository URI.
fn list_prefix(uri: &str) -> String {
    let path = uri
        .split_once("://")
        .map_or(uri, |(_, rest)| rest)
        .trim_end_matches('/');
    format!("{}_", path.replace('/', "_"))
}

/// Package names of a Recommends field, the first of each alternative and
/// without version constraints or architecture qualifiers.
fn recommended(field: &str) -> Vec<String> {
    field
        .split(',')
        .filter_map(|relation| relation.split('|').next())
        .filter_map(|choice| choice.split_whitespace().next())
        .map(|name| name.split(':').next().unwrap_or(name).to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Every stanza of `apt-cache show` output (a package may appear in two suites).
fn all_stanzas(text: &str) -> Vec<Stanza> {
    text.split("\n\n")
        .map(|paragraph| {
            paragraph
                .lines()
                .filter(|l| !l.starts_with(' '))
                .filter_map(|l| l.split_once(": "))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect::<Stanza>()
        })
        .filter(|stanza| stanza.contains_key("Package"))
        .collect()
}

fn pool_file(stanza: &Stanza) -> Result<PoolFile> {
    let name = stanza.get("Package").cloned().unwrap_or_default();
    let get = |key: &str| {
        stanza
            .get(key)
            .cloned()
            .ok_or_else(|| Error::invalid(format!("{name} has no {key}")))
    };
    let file = PoolFile {
        package: name.clone(),
        version: get("Version")?,
        priority: stanza
            .get("Priority")
            .cloned()
            .unwrap_or_else(|| "optional".into()),
        section: stanza
            .get("Section")
            .cloned()
            .unwrap_or_else(|| "misc".into()),
        filename: get("Filename")?,
        size: get("Size")?
            .parse()
            .map_err(|_| Error::invalid(format!("{name}: bad Size")))?,
        sha256: get("SHA256")?,
        base_url: None,
    };
    file.file_name()?;
    Ok(file)
}

/// Every installer component of `SUITE` except the kernel's (the medium uses
/// the pinned backports kernel udebs), from the gpgv-verified index of the
/// same `InRelease` APT used.
fn pin_udebs(work: &Path, inrelease_sha256: &str, fetch: &dyn Fetch) -> Result<Vec<PoolFile>> {
    let inrelease = work.join("udeb-InRelease");
    fetch.fetch(&format!("{MIRROR}dists/{SUITE}/InRelease"), &inrelease)?;
    ensure(sha256_file(&inrelease)? == inrelease_sha256, || {
        "the Debian archive changed while pinning; run pin-dvd again".into()
    })?;
    let verified = work.join("udeb-Release");
    Cmd::new("gpgv")
        .args(["--keyring", ARCHIVE_KEYRING, "--output"])
        .arg(&verified)
        .arg(&inrelease)
        .run()?;
    let release = read_text(&verified)?;
    let (_, index) = pin::signed_index(&release, MIRROR, SUITE, UDEB_INDEX, work, fetch)?;
    index
        .values()
        .filter(|stanza| !stanza.contains_key("Kernel-Version"))
        .map(pool_file)
        .collect()
}

/// An isolated APT for arm64 with an empty package database, Debian's archive
/// keyring and TillyOS's kernel pin, as the installed system will have.
struct Apt {
    root: PathBuf,
    config: PathBuf,
}

impl Apt {
    /// Debian's archive and the vendors' repositories, for pinning.
    fn new(work: &Path, repo: &Repo) -> Result<Self> {
        let root = Self::prepare(work, repo)?;
        let mut sources = String::new();
        for suite in SUITES {
            sources += &format!(
                "deb [signed-by={ARCHIVE_KEYRING}] {MIRROR} {suite} {}\n",
                COMPONENTS.join(" ")
            );
        }
        for (name, uri, suite, key) in VENDORS {
            let keyring = root.join(format!("etc/{name}.asc"));
            let source = repo.root.join(key);
            fs::copy(&source, &keyring).at(&source)?;
            sources += &format!(
                "deb [arch=arm64 signed-by={}] {uri} {suite} main\n",
                keyring.display()
            );
        }
        Self::configure(root, &sources)
    }

    /// Only the staged medium, as the installer sees it.
    fn medium(work: &Path, repo: &Repo, tree: &Path) -> Result<Self> {
        let root = Self::prepare(work, repo)?;
        let sources = format!(
            "deb [trusted=yes] file:{} {SUITE} {}\n",
            tree.display(),
            COMPONENTS.join(" ")
        );
        Self::configure(root, &sources)
    }

    /// An empty package database with the target's backports preferences.
    fn prepare(work: &Path, repo: &Repo) -> Result<PathBuf> {
        let root = work.join("apt");
        for dir in [
            "etc/preferences.d",
            "etc/apt.conf.d",
            "state/lists/partial",
            "cache/archives/partial",
        ] {
            fs::create_dir_all(root.join(dir)).at(&root)?;
        }
        write(&root.join("state/status"), b"")?;
        for name in ["kernel-backports", "mesa-backports"] {
            let pref = repo
                .overlay()
                .join(format!("usr/share/tillyos/{name}.pref"));
            fs::copy(
                &pref,
                root.join(format!("etc/preferences.d/tillyos-{name}.pref")),
            )
            .at(&pref)?;
        }
        Ok(root)
    }

    fn configure(root: PathBuf, sources: &str) -> Result<Self> {
        write(&root.join("etc/sources.list"), sources)?;
        let r = root.display();
        let config = root.join("apt.conf");
        write(
            &config,
            format!(
                "Dir::State \"{r}/state\";\nDir::State::status \"{r}/state/status\";\n\
                 Dir::Cache \"{r}/cache\";\nDir::Etc::sourcelist \"{r}/etc/sources.list\";\n\
                 Dir::Etc::sourceparts \"-\";\nDir::Etc::preferences \"-\";\n\
                 Dir::Etc::preferencesparts \"{r}/etc/preferences.d\";\n\
                 Dir::Etc::parts \"{r}/etc/apt.conf.d\";\n\
                 APT::Architecture \"arm64\";\nAPT::Architectures {{ \"arm64\"; }};\n\
                 APT::Install-Recommends \"false\";\nDebug::NoLocking \"true\";\n"
            ),
        )?;
        Ok(Apt { root, config })
    }

    fn lists(&self) -> PathBuf {
        self.root.join("state/lists")
    }

    fn cmd(&self, program: &str) -> Cmd {
        Cmd::new(program)
            .env("APT_CONFIG", &self.config)
            .env("LC_ALL", "C.UTF-8")
    }

    fn run(&self, program: &str, args: &[&str]) -> Result<()> {
        self.cmd(program).args(args).run()
    }

    fn text_owned(&self, program: &str, args: &[String]) -> Result<String> {
        self.cmd(program).args(args).text()
    }
}

/// Every TillyOS package the medium carries: the packages every installation
/// gets (`make packages`), the optional app collections (`make
/// apps-packages`) and ShellMate (`make shellmate-package`).
pub fn local_packages(repo: &Repo) -> Result<Vec<PathBuf>> {
    let mut debs = crate::packages::built(repo)?;
    for (dir, target) in [
        ("build/apps-packages", "apps-packages"),
        ("build/shellmate-package", "shellmate-package"),
    ] {
        let dir = repo.root.join(dir);
        let mut found = Vec::new();
        if dir.is_dir() {
            for entry in fs::read_dir(&dir).at(&dir)? {
                let path = entry.at(&dir)?.path();
                if path.extension().is_some_and(|e| e == "deb") {
                    found.push(path);
                }
            }
        }
        ensure(!found.is_empty(), || {
            format!(
                "no packages in {}; run `make {target}` first",
                dir.display()
            )
        })?;
        found.sort();
        debs.extend(found);
    }
    Ok(debs)
}

/// Inputs of the DVD archive that come from other pins and local builds.
pub struct Extra<'a> {
    pub kernel: &'a KernelLock,
    /// The pinned kernel udebs, in `kernel.udebs` order.
    pub kernel_udebs: &'a [PathBuf],
    pub firmware: &'a PackageLock,
    pub firmware_deb: &'a Path,
    /// `local_packages`.
    pub local: &'a [PathBuf],
}

/// Download the pinned archive and pack it as an ISO 9660 image in `work`.
pub fn stage(
    repo: &Repo,
    lock: &DvdLock,
    extra: &Extra,
    fetch: &(dyn Fetch + Sync),
    work: &Path,
) -> Result<PathBuf> {
    let cache = repo.downloads().join("dvd-pool");
    prefetch(&cache, lock, fetch)?;
    // Build the tree next to the cache so pool files are hard links.
    let tree_dir = TempDir::new_in(&repo.downloads(), ".dvd-tree-")?;
    let tree = tree_dir.path();
    let mut overrides: BTreeMap<&str, String> = BTreeMap::new();
    note(format!(
        "verifying {} pinned packages and {} installer components ({}) into the DVD tree",
        lock.packages.len(),
        lock.udebs.len(),
        megabytes(pool_bytes(lock))
    ));
    for (kind, files) in [("deb", &lock.packages), ("udeb", &lock.udebs)] {
        for file in files.iter() {
            let cached = fetch::cached(
                &cache,
                file.file_name()?,
                &format!("{}{}", source_url(lock, file)?, file.filename),
                &file.sha256,
                Some(file.size),
                fetch,
            )?;
            place(&cached, &tree.join(&file.filename))?;
            let key = if kind == "udeb" {
                "udeb"
            } else {
                file.component()?
            };
            *overrides.entry(key).or_default() +=
                &format!("{} {} {}\n", file.package, file.priority, file.section);
        }
    }
    for (udeb, path) in extra.kernel.udebs.iter().zip(extra.kernel_udebs) {
        place(path, &tree.join(&udeb.filename))?;
    }
    let firmware_path = extra
        .firmware
        .url
        .split_once("/debian/")
        .map(|(_, path)| path)
        .filter(|path| path.starts_with("pool/non-free-firmware/") && !path.contains(".."))
        .ok_or_else(|| Error::invalid("firmware URL is not a Debian pool path"))?;
    place(extra.firmware_deb, &tree.join(firmware_path))?;
    note(format!(
        "adding the kernel, firmware and {} TillyOS packages",
        extra.local.len()
    ));
    let mut local_names = Vec::new();
    for deb in extra.local {
        let package = Cmd::new("dpkg-deb")
            .arg("--field")
            .arg(deb)
            .arg("Package")
            .text()?;
        let package = package.trim();
        ensure(
            !package.is_empty()
                && package
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+-.".contains(&b)),
            || format!("{} has no valid package name", deb.display()),
        )?;
        local_names.push(package.to_owned());
        let name = deb
            .file_name()
            .ok_or_else(|| Error::invalid("package has no file name"))?;
        place(
            deb,
            &tree
                .join("pool/main")
                .join(&package[..1])
                .join(package)
                .join(name),
        )?;
    }

    let dists = tree.join("dists").join(SUITE);
    for component in COMPONENTS {
        let pool = tree.join("pool").join(component);
        let index = dists.join(component).join("binary-arm64");
        fs::create_dir_all(&index).at(&index)?;
        let packages = if pool.is_dir() {
            note(format!("indexing {component}"));
            let override_file = work.join(format!("override.{component}"));
            write(
                &override_file,
                overrides.get(component).cloned().unwrap_or_default(),
            )?;
            only_with_extension(
                &Cmd::new("apt-ftparchive")
                    .arg("packages")
                    .arg(format!("pool/{component}"))
                    .arg(&override_file)
                    .cwd(tree)
                    .text()?,
                ".deb",
            )
        } else {
            String::new()
        };
        write_index(&index, &packages)?;
    }
    note("indexing the installer components");
    let override_udeb = work.join("override.udeb");
    write(
        &override_udeb,
        overrides.get("udeb").cloned().unwrap_or_default(),
    )?;
    let udebs = only_with_extension(
        &Cmd::new("apt-ftparchive")
            .arg("packages")
            .arg("pool/main")
            .arg(&override_udeb)
            .cwd(tree)
            .text()?,
        ".udeb",
    );
    ensure(
        udebs.contains("\nPackage: anna\n") || udebs.starts_with("Package: anna\n"),
        || "the DVD udeb index has no anna".into(),
    )?;
    let index = dists.join("main/debian-installer/binary-arm64");
    fs::create_dir_all(&index).at(&index)?;
    write_index(&index, &udebs)?;
    write_release(&dists, work)?;
    check_offline_installs(repo, tree, &local_names, &work.join("offline-check"))?;
    std::os::unix::fs::symlink(SUITE, tree.join("dists/stable")).at(tree)?;

    let disk = tree.join(".disk");
    fs::create_dir(&disk).at(&disk)?;
    write(
        &disk.join("info"),
        "TillyOS 13 Magneton DVD arm64 (Debian trixie)",
    )?;
    write(&disk.join("base_installable"), b"")?;
    write(&disk.join("base_components"), "main\n")?;
    // A complete single medium: apt-setup does not ask for more discs.
    write(&disk.join("cd_type"), "full_cd/single\n")?;

    note("writing the ISO 9660 package partition (xorriso)");
    let iso = work.join("dvd.iso");
    Cmd::new("xorriso")
        .args([
            "-as",
            "mkisofs",
            "-quiet",
            "-r",
            "-iso-level",
            "3",
            "-V",
            DVD_VOLUME_ID,
            "-o",
        ])
        .arg(&iso)
        .arg(tree)
        .env("SOURCE_DATE_EPOCH", SOURCE_DATE_EPOCH.to_string())
        .run()?;
    Ok(iso)
}

/// A progress line within the DVD step of the image build.
fn note(message: impl std::fmt::Display) {
    eprintln!("tillyos:          {message}");
}

fn megabytes(bytes: u64) -> String {
    format!("{:.0} MB", bytes as f64 / 1e6)
}

/// Simultaneous downloads when the pool cache is filled: a re-pin can add a
/// thousand files, and one at a time they wait on the network, not the CPU.
const DOWNLOADS: usize = 8;

/// Download every pinned file missing from `cache`, `DOWNLOADS` at a time,
/// each verified against its pin as `fetch::cached` always does (it stages
/// each file apart and links it in, so parallel callers never collide).
/// Every download is tried; the first error is returned.
fn prefetch(cache: &Path, lock: &DvdLock, fetch: &(dyn Fetch + Sync)) -> Result<()> {
    let mut missing = Vec::new();
    for file in lock.packages.iter().chain(&lock.udebs) {
        if !crate::fsutil::path_occupied(&cache.join(file.file_name()?))? {
            missing.push(file);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let total = missing.len();
    let total_bytes: u64 = missing.iter().map(|file| file.size).sum();
    note(format!(
        "downloading {total} pinned files ({}), {DOWNLOADS} at a time",
        megabytes(total_bytes)
    ));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let done_bytes = std::sync::atomic::AtomicU64::new(0);
    // About every 5 %, and at the end.
    let every = (total / 20).max(1);
    let first_error = std::sync::Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..DOWNLOADS.min(missing.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(file) = missing.get(index) else {
                        break;
                    };
                    let result = file.file_name().and_then(|name| {
                        fetch::cached(
                            cache,
                            name,
                            &format!("{}{}", source_url(lock, file)?, file.filename),
                            &file.sha256,
                            Some(file.size),
                            fetch,
                        )
                    });
                    if let Err(error) = result {
                        note(format!("download failed: {error}"));
                        let mut slot = first_error.lock().unwrap_or_else(|e| e.into_inner());
                        slot.get_or_insert(error);
                    }
                    let bytes = done_bytes
                        .fetch_add(file.size, std::sync::atomic::Ordering::Relaxed)
                        + file.size;
                    let count = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if count.is_multiple_of(every) || count == total {
                        note(format!(
                            "downloaded {count}/{total} files ({} of {})",
                            megabytes(bytes),
                            megabytes(total_bytes)
                        ));
                    }
                }
            });
        }
    });
    match first_error.into_inner().unwrap_or_else(|e| e.into_inner()) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

/// The desktop tasks the Software selection offers (see the pre-pkgsel hook).
pub const DESKTOP_TASKS: [&str; 3] = [
    "task-gnome-desktop",
    "task-xfce-desktop",
    "task-kde-desktop",
];

/// The tasks tasksel installs with any desktop on a TillyOS laptop: the
/// common desktop task, laptop and English support and the SSH server.
const DESKTOP_COMPANIONS: [&str; 4] = [
    "task-desktop",
    "task-laptop",
    "task-english",
    "task-ssh-server",
];

/// Recommendations Debian's trixie archive does not offer for arm64, so an
/// online installation skips them too. Each needs a reason.
const ARCHIVE_LACKS: [&str; 2] = [
    // gvfs-backends (GNOME) recommends it, but trixie has no wsdd package at
    // all (only wsdd2, which provides nothing named wsdd).
    "wsdd",
    // plasma-discover (KDE) recommends it; trixie has no such package.
    "software-properties-qt",
];

/// `package: recommendation` for every recommendation of an `installed`
/// package that nothing in `index` (by name or Provides) can satisfy.
fn missing_recommendations(
    index: &BTreeMap<String, pin::Stanza>,
    installed: &[String],
) -> Vec<String> {
    let names = |field: &str| -> Vec<String> {
        field
            .split([',', '|'])
            .filter_map(|choice| choice.split_whitespace().next())
            .map(|name| name.split(':').next().unwrap_or(name).to_owned())
            .filter(|name| !name.is_empty())
            .collect()
    };
    let mut offered: BTreeSet<String> = index.keys().cloned().collect();
    for stanza in index.values() {
        offered.extend(names(stanza.get("Provides").map_or("", String::as_str)));
    }
    let mut missing = Vec::new();
    for package in installed {
        let Some(stanza) = index.get(package) else {
            continue;
        };
        for relation in stanza
            .get("Recommends")
            .map_or("", String::as_str)
            .split(',')
        {
            let choices = names(relation);
            if choices.is_empty()
                || choices
                    .iter()
                    .any(|name| offered.contains(name) || ARCHIVE_LACKS.contains(&name.as_str()))
            {
                continue;
            }
            missing.push(format!("{package}: {}", relation.trim()));
        }
    }
    missing
}

/// Install, with APT and the staged medium as the only source, what the
/// installer can install: the base system, every TillyOS package and the
/// hooks' packages with each offered desktop (recommendations on, as tasksel
/// installs), then each collection's recommendations the way the Office hook
/// satisfies them. A package the medium lacks then stops the build, instead
/// of an installation on the Chromebook.
fn check_offline_installs(repo: &Repo, tree: &Path, local: &[String], work: &Path) -> Result<()> {
    fs::create_dir_all(work).at(work)?;
    note("checking offline installation with APT and only the medium");
    let apt = Apt::medium(work, repo, tree)?;
    apt.run("apt-get", &["update", "-q"])?;
    let index = read_text(&tree.join(format!("dists/{SUITE}/main/binary-arm64/Packages")))?;
    let packages = pin::parse_packages(&index);
    let base = packages
        .values()
        .filter(|stanza| {
            stanza
                .get("Priority")
                .is_some_and(|p| BASE_PRIORITIES.contains(&p.as_str()))
        })
        .map(|stanza| stanza["Package"].clone());
    let common: Vec<String> = base
        .chain(
            DVD_PACKAGES
                .iter()
                .filter(|name| !DESKTOP_TASKS.contains(name))
                .map(|name| (*name).to_owned()),
        )
        .chain(EXCLUDED.iter().map(|name| (*name).to_owned()))
        .chain(local.iter().cloned())
        .collect();
    for desktop in DESKTOP_TASKS {
        note(format!(
            "checking {desktop} installs offline, recommendations included"
        ));
        let mut args: Vec<String> = ["install", "-s", "-q", "-o", "APT::Install-Recommends=true"]
            .map(str::to_owned)
            .to_vec();
        args.push(desktop.to_owned());
        args.extend(common.iter().cloned());
        apt.text_owned("apt-get", &args).map_err(|error| {
            Error::invalid(format!(
                "the DVD medium cannot install {desktop} offline: {error}"
            ))
        })?;
        // APT skips a recommendation it cannot find without a word, so check
        // that the desktop as the pin resolved it (with TillyOS and its
        // companion tasks) has every recommendation on the medium.
        let mut args: Vec<String> = ["install", "-s", "-q", "-o", "APT::Install-Recommends=true"]
            .map(str::to_owned)
            .to_vec();
        args.extend(DESKTOP_COMPANIONS.iter().map(|name| (*name).to_owned()));
        args.push(desktop.to_owned());
        args.extend(local.iter().cloned());
        let installed: Vec<String> = installs(&apt.text_owned("apt-get", &args)?)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let missing = missing_recommendations(&packages, &installed);
        ensure(missing.is_empty(), || {
            format!(
                "the DVD medium lacks recommendations an online {desktop} installation \
                 installs (re-pin with `tillyos installer pin-dvd`):\n{}",
                missing.join("\n")
            )
        })?;
    }
    for name in local {
        let recommends = packages
            .get(name)
            .and_then(|stanza| stanza.get("Recommends"))
            .map_or("", String::as_str);
        if recommends.is_empty() {
            continue;
        }
        note(format!("checking the recommendations of {name}"));
        apt.text_owned(
            "apt-get",
            &["satisfy", "-s", "-q", recommends].map(str::to_owned),
        )
        .map_err(|error| {
            Error::invalid(format!(
                "the DVD medium lacks recommendations of {name}: {error}"
            ))
        })?;
    }
    Ok(())
}

/// The stanzas of an `apt-ftparchive packages` index whose file has
/// `extension`: it indexes `.deb` and `.udeb` files alike, whatever the
/// options, and the installer must never load ordinary packages (or apt
/// see udebs).
fn only_with_extension(index: &str, extension: &str) -> String {
    index
        .split("\n\n")
        .filter(|stanza| {
            stanza
                .lines()
                .any(|line| line.starts_with("Filename: ") && line.ends_with(extension))
        })
        .fold(String::new(), |mut out, stanza| {
            out.push_str(stanza.trim_end_matches('\n'));
            out.push_str("\n\n");
            out
        })
}

/// The repository a pinned file is downloaded from: Debian's, or one of the
/// known vendors' (a lock cannot send the build anywhere else).
fn source_url<'a>(lock: &'a DvdLock, file: &'a PoolFile) -> Result<&'a str> {
    match &file.base_url {
        None => Ok(&lock.base_url),
        Some(url) if VENDORS.iter().any(|(_, uri, _, _)| uri == url) => Ok(url),
        Some(url) => Err(Error::invalid(format!(
            "{} comes from an unknown repository {url}",
            file.package
        ))),
    }
}

/// Hard-link (or copy, across file systems) a pool file into the tree.
fn place(from: &Path, to: &Path) -> Result<()> {
    let parent = to
        .parent()
        .ok_or_else(|| Error::invalid("pool file has no directory"))?;
    fs::create_dir_all(parent).at(parent)?;
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to).at(from)?;
    }
    Ok(())
}

fn write_index(dir: &Path, packages: &str) -> Result<()> {
    write(&dir.join("Packages"), packages)?;
    Cmd::new("gzip")
        .args(["-9", "-n", "-c", "--"])
        .arg(dir.join("Packages"))
        .stdout_to(&dir.join("Packages.gz"))
}

/// Debian's Release fields for the medium's suite, with a fixed date.
fn write_release(dists: &Path, work: &Path) -> Result<()> {
    let date = Cmd::new("date")
        .args(["-u", "-R", "-d", &format!("@{SOURCE_DATE_EPOCH}")])
        .text()?;
    let field = |name: &str, value: &str| format!("APT::FTPArchive::Release::{name}={value}");
    let release = Cmd::new("apt-ftparchive")
        .args(["-o", &field("Origin", "Debian")])
        .args(["-o", &field("Label", "TillyOS DVD")])
        .args(["-o", &field("Suite", "stable")])
        .args(["-o", &field("Codename", SUITE)])
        .args(["-o", &field("Architectures", "arm64")])
        .args(["-o", &field("Components", &COMPONENTS.join(" "))])
        .args([
            "-o",
            &field(
                "Description",
                "TillyOS DVD: Debian 13 packages for Magneton",
            ),
        ])
        .arg("release")
        .arg(".")
        .cwd(dists)
        .text()?;
    let release: String = release
        .lines()
        .map(|line| {
            if line.starts_with("Date: ") {
                format!("Date: {}\n", date.trim())
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    let staged = work.join("Release");
    write(&staged, release)?;
    fs::rename(&staged, dists.join("Release"))
        .or_else(|_| fs::copy(&staged, dists.join("Release")).map(|_| ()))
        .at(&staged)
}

/// Total bytes of the pinned pool files (for reports).
pub fn pool_bytes(lock: &DvdLock) -> u64 {
    lock.packages
        .iter()
        .chain(&lock.udebs)
        .map(|f| f.size)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_installs_skip_local_and_excluded_packages() {
        let text = "NOTE: simulation\nInst libc6 (2.41-12 Debian:13.8/stable [arm64])\n\
                    Inst tillyos-tools (0.1.0~dev4 local-deb [arm64])\n\
                    Inst firmware-mediatek (20250410-2 Debian:13.8/stable [all])\n\
                    Inst linux-image-arm64 (7.3.4-1~bpo13+1 Debian Backports:stable-backports [arm64])\n\
                    Conf libc6 (2.41-12 Debian:13.8/stable [arm64])\n";
        assert_eq!(
            installs(text),
            vec![
                ("libc6".to_owned(), "2.41-12".to_owned()),
                ("linux-image-arm64".to_owned(), "7.3.4-1~bpo13+1".to_owned()),
            ]
        );
    }

    #[test]
    fn every_offered_desktop_is_pinned_for_the_medium() {
        for desktop in DESKTOP_TASKS {
            assert!(DVD_PACKAGES.contains(&desktop), "{desktop}");
        }
    }

    /// The KDE installation of 2026-12-04: the medium carried kde-standard but
    /// not plasma-desktop's kio-extras or sddm's theme, so KDE had no
    /// wallpaper previews and SDDM no TillyOS background, and APT said nothing.
    #[test]
    fn recommendations_missing_from_the_medium_are_found() {
        let index = pin::parse_packages(
            "Package: plasma-desktop\nRecommends: kio-extras, kwin-wayland | kwin-x11, fonts-noto (>= 1)\n\n\
             Package: sddm\nRecommends: libpam-systemd, sddm-theme-debian-breeze | sddm-theme\n\n\
             Package: kwin-x11\n\n\
             Package: fonts-noto\n\n\
             Package: systemd\nProvides: libpam-systemd (= 257)\n\n\
             Package: unrelated\nRecommends: absent\n",
        );
        let installed = ["plasma-desktop", "sddm", "not-in-index"].map(str::to_owned);
        assert_eq!(
            missing_recommendations(&index, &installed),
            [
                "plasma-desktop: kio-extras",
                "sddm: sddm-theme-debian-breeze | sddm-theme",
            ]
        );
        let complete = pin::parse_packages(
            "Package: sddm\nRecommends: sddm-theme-debian-breeze | sddm-theme\n\n\
             Package: sddm-theme-breeze\nProvides: sddm-theme\n",
        );
        assert!(missing_recommendations(&complete, &["sddm".to_owned()]).is_empty());
    }

    #[test]
    fn prefetch_downloads_missing_files_in_parallel_and_reports_a_bad_one() -> Result<()> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Counting {
            calls: AtomicUsize,
            running: AtomicUsize,
            most: AtomicUsize,
        }
        impl Fetch for Counting {
            fn fetch(&self, url: &str, destination: &Path) -> Result<()> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
                self.most.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(50));
                self.running.fetch_sub(1, Ordering::SeqCst);
                crate::fsutil::write(destination, url.rsplit('/').next().unwrap_or_default())
            }
        }
        let dir = TempDir::new("tillyos-prefetch-")?;
        let sha = |content: &str| -> Result<String> {
            let file = dir.path().join("sha");
            crate::fsutil::write(&file, content)?;
            sha256_file(&file)
        };
        let pool = |name: &str, sha256: String| PoolFile {
            package: name.into(),
            version: "1".into(),
            priority: "optional".into(),
            section: "misc".into(),
            filename: format!("pool/main/p/{name}.deb"),
            size: format!("{name}.deb").len() as u64,
            sha256,
            base_url: None,
        };
        let mut packages = Vec::new();
        for index in 0..12 {
            let name = format!("p{index:02}");
            packages.push(pool(&name, sha(&format!("{name}.deb"))?));
        }
        let mut lock = DvdLock {
            base_url: "https://deb.debian.org/debian/".into(),
            inrelease_sha256: BTreeMap::new(),
            packages,
            udebs: Vec::new(),
        };
        let cache = dir.path().join("cache");
        // One file is cached already: it is not downloaded again.
        fs::create_dir_all(&cache).at(&cache)?;
        crate::fsutil::write(&cache.join("p00.deb"), "p00.deb")?;
        let fetch = Counting {
            calls: AtomicUsize::new(0),
            running: AtomicUsize::new(0),
            most: AtomicUsize::new(0),
        };
        prefetch(&cache, &lock, &fetch)?;
        assert_eq!(fetch.calls.load(Ordering::SeqCst), 11);
        assert!(
            fetch.most.load(Ordering::SeqCst) > 1,
            "downloads ran one at a time"
        );
        for file in &lock.packages {
            assert!(cache.join(file.file_name()?).is_file());
        }
        // A file that fails its pin fails the call, the others still arrive.
        lock.packages.push(pool("zbad", "0".repeat(64)));
        lock.packages.push(pool("zgood", sha("zgood.deb")?));
        assert!(prefetch(&cache, &lock, &fetch).is_err());
        assert!(!cache.join("zbad.deb").exists());
        assert!(cache.join("zgood.deb").is_file());
        Ok(())
    }

    #[test]
    fn every_desktop_companion_task_is_on_the_medium() {
        for task in DESKTOP_COMPANIONS {
            assert!(DVD_PACKAGES.contains(&task), "{task}");
        }
    }

    #[test]
    fn recommendations_and_list_names_are_parsed() {
        assert_eq!(
            recommended("firefox-esr, vlc (>= 3) | mpv, code:arm64,\n gimp"),
            vec!["firefox-esr", "vlc", "code", "gimp"]
        );
        assert!(recommended("").is_empty());
        assert_eq!(
            list_prefix("https://dl.google.com/linux/chrome-stable/deb/"),
            "dl.google.com_linux_chrome-stable_deb_"
        );
    }

    #[test]
    fn vendor_files_come_only_from_known_repositories() {
        let lock = DvdLock {
            base_url: MIRROR.into(),
            inrelease_sha256: BTreeMap::new(),
            packages: Vec::new(),
            udebs: Vec::new(),
        };
        let mut file = PoolFile {
            package: "code".into(),
            version: "1".into(),
            priority: "optional".into(),
            section: "devel".into(),
            filename: "pool/main/c/code/code_1_arm64.deb".into(),
            size: 1,
            sha256: "0".repeat(64),
            base_url: None,
        };
        assert_eq!(source_url(&lock, &file).ok(), Some(MIRROR));
        file.base_url = Some(VENDORS[1].1.into());
        assert_eq!(source_url(&lock, &file).ok(), Some(VENDORS[1].1));
        file.base_url = Some("https://example.invalid/".into());
        assert!(source_url(&lock, &file).is_err());
    }

    #[test]
    fn indexes_keep_only_their_own_package_kind() {
        let anna = "Package: anna\nFilename: pool/main/a/anna/anna_1_arm64.udeb\n\n";
        let adduser = "Package: adduser\nFilename: pool/main/a/adduser/adduser_3_all.deb\n\n";
        let index = format!("{anna}{adduser}");
        assert_eq!(only_with_extension(&index, ".udeb"), anna);
        assert_eq!(only_with_extension(&index, ".deb"), adduser);
        assert_eq!(only_with_extension("", ".deb"), "");
    }

    #[test]
    fn pool_paths_are_validated() {
        let file = |filename: &str| PoolFile {
            package: "p".into(),
            version: "1".into(),
            priority: "optional".into(),
            section: "misc".into(),
            filename: filename.into(),
            size: 1,
            sha256: "0".repeat(64),
            base_url: None,
        };
        assert_eq!(
            file("pool/main/p/p/p_1_all.deb").component().ok(),
            Some("main")
        );
        assert_eq!(
            file("pool/main/p/p/p_1_all.udeb").file_name().ok(),
            Some("p_1_all.udeb")
        );
        assert!(file("pool/main/../p_1_all.deb").file_name().is_err());
        assert!(file("dists/p_1_all.deb").file_name().is_err());
        assert!(file("pool/main/p/p/p_1_all.tar").file_name().is_err());
    }
}
