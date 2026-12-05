use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, read, read_text, write};
use tillyos::process::Cmd;

const HELP: &str = "Usage: tillyos-apps COMMAND

  status                    Show the status of installed collections' applications.
  flatpak [--user] [--dry-run]
                            Install supported Flathub applications.
  repo-add NAME             Add a vendor repository again (requires root).

Install collections with apt, for example: sudo apt install tillyos-apps";
const FLATHUB: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let share = std::env::var_os("TILLYOS_APPS_SHARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/share/tillyos-apps"));
    let result = match args.as_slice() {
        [] | ["help" | "--help" | "-h"] => {
            println!("{HELP}");
            Ok(())
        }
        ["status"] => status(&share),
        ["flatpak", options @ ..] => flatpak_install(&share, options),
        ["repo-add", name] => repo_add(&share, name),
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tillyos-apps: {error}");
            ExitCode::FAILURE
        }
    }
}

fn names(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(',')
        .filter_map(|item| item.trim().split(['|', '(', ':', ' ']).next())
        .filter(|item| !item.is_empty())
}

fn architecture() -> Result<String> {
    Ok(Cmd::new("dpkg")
        .arg("--print-architecture")
        .text()?
        .trim()
        .into())
}

fn publish_public(path: &Path, contents: impl AsRef<[u8]>) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::invalid("Missing vendor file parent directory"))?;
    let stage = TempDir::new_in(parent, ".tillyos-vendor-")?;
    let file = stage.path().join("file");
    write(&file, contents)?;
    Cmd::new("chmod").arg("0644").arg(&file).run()?;
    fs::rename(&file, path).at(path)
}

struct Vendor {
    config: BTreeMap<String, String>,
}

impl Vendor {
    fn open(share: &Path, name: &str) -> Result<Self> {
        ensure(
            !name.is_empty()
                && !name.starts_with('.')
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)),
            || format!("Invalid repository name: {name}"),
        )?;
        let path = share.join("repos").join(format!("{name}.conf"));
        let text = read_text(&path).map_err(|error| {
            Error::invalid(format!(
                "Unknown repository {name} (install tillyos-repo-{name}): {error}"
            ))
        })?;
        let config = text
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .filter_map(|line| {
                let (key, value) = line.split_once('=')?;
                let value = value
                    .strip_prefix('"')
                    .and_then(|value| value.strip_suffix('"'))
                    .or_else(|| {
                        value
                            .strip_prefix('\'')
                            .and_then(|value| value.strip_suffix('\''))
                    })
                    .unwrap_or(value);
                Some((key.to_owned(), value.to_owned()))
            })
            .collect();
        Ok(Self { config })
    }

    fn get(&self, field: &str) -> Result<&str> {
        self.config.get(field).map(String::as_str).ok_or_else(|| {
            Error::invalid(format!(
                "Missing {field} in vendor repository configuration"
            ))
        })
    }

    fn supports(&self, arch: &str) -> Result<bool> {
        Ok(self
            .get("architectures")?
            .split_whitespace()
            .any(|item| item == arch))
    }
}

fn repo_add(share: &Path, name: &str) -> Result<()> {
    let vendor = Vendor::open(share, name)?;
    ensure(Cmd::new("id").arg("-u").text()?.trim() == "0", || {
        "repo-add must run as root".into()
    })?;
    let arch = architecture()?;
    let title = vendor.get("title")?;
    if !vendor.supports(&arch)? {
        println!("{title} is not offered for {arch}: repository not added.");
        return Ok(());
    }
    let config = Cmd::new("apt-config")
        .args(["shell", "dir", "Dir::Etc::sourceparts/d"])
        .text()?;
    let directory = Path::new(
        config
            .trim()
            .trim_end_matches(';')
            .strip_prefix("dir='")
            .and_then(|value| value.strip_suffix('\''))
            .unwrap_or("/etc/apt/sources.list.d"),
    );
    let sources = directory.join(vendor.get("sources")?);
    let keyring = Path::new(vendor.get("keyring")?);
    let marker = format!("# Added by tillyos-repo-{name}; removing that package removes it.");
    let mut existing = vec![PathBuf::from("/etc/apt/sources.list")];
    for entry in fs::read_dir(directory).at(directory)? {
        let path = entry.at(directory)?.path();
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| matches!(ext, "list" | "sources"))
        {
            existing.push(path);
        }
    }
    for path in existing.into_iter().filter(|path| path.is_file()) {
        let text = read_text(&path)?;
        if path == sources && text.lines().next() == Some(marker.as_str()) {
            continue;
        }
        let pattern = format!(
            "^[[:space:]]*(deb[[:space:]]|URIs:).*{}",
            vendor.get("match")?
        );
        let (code, stderr) = Cmd::new("grep")
            .args(["-Eqi", "--", &pattern])
            .arg(&path)
            .probe()?;
        ensure(code == 0 || code == 1, || stderr)?;
        if code == 0 {
            println!(
                "{title} repository already configured in {}: left unchanged.",
                path.display()
            );
            return Ok(());
        }
    }
    publish_public(
        keyring,
        read(&share.join("keys").join(format!("{name}.gpg")))?,
    )?;
    publish_public(
        &sources,
        format!(
            "{marker}\nTypes: deb\nURIs: {}\nSuites: {}\nComponents: {}\nArchitectures: {arch}\nSigned-By: {}\n",
            vendor.get("uri")?,
            vendor.get("suite")?,
            vendor.get("components")?,
            keyring.display()
        ),
    )?;
    println!(
        "{title} repository added. Run \"sudo apt update\" before installing {}.",
        vendor.get("application")?
    );
    Ok(())
}

fn missing_sources(arch: &str) -> Result<Vec<String>> {
    let format = "$(REPO_URI) $(ARCHITECTURE)";
    let apt = || Cmd::new("apt-get").arg("indextargets");
    let fetched = apt()
        .args(["--format", format, "Identifier: Packages"])
        .text()?;
    let configured = apt()
        .args([
            "--no-release-info",
            "--format",
            format,
            "Identifier: Packages",
        ])
        .text()?;
    let fetched: BTreeSet<_> = fetched.lines().collect();
    let configured: BTreeSet<_> = configured.lines().collect();
    Ok(configured
        .difference(&fetched)
        .filter_map(|line| line.rsplit_once(' '))
        .filter(|(_, candidate)| *candidate == arch)
        .map(|(uri, _)| uri.to_owned())
        .collect())
}

struct InstalledPackage<'a> {
    recommends: &'a str,
    suggests: &'a str,
    enhances: &'a str,
}

fn status(share: &Path) -> Result<()> {
    let arch = architecture()?;
    let package_list = Cmd::new("dpkg-query")
        .args([
            "-W",
            "-f=${db:Status-Abbrev}\t${Package}\t${Recommends}\t${Suggests}\t${Enhances}\n",
        ])
        .text()?;
    let installed: BTreeMap<_, _> = package_list
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(5, '\t');
            matches!(fields.next()?, "ii " | "hi ").then_some(())?;
            let name = fields.next()?;
            let package = InstalledPackage {
                recommends: fields.next()?,
                suggests: fields.next()?,
                enhances: fields.next()?,
            };
            Some((name, package))
        })
        .collect();
    let collections: Vec<_> = installed
        .iter()
        .filter(|&(&name, _)| name.starts_with("tillyos-apps") && name != "tillyos-apps-common")
        .collect();
    if collections.is_empty() {
        println!(
            "No TillyOS application collection is installed.\nInstall one with apt, for example: sudo apt install tillyos-apps"
        );
        return Ok(());
    }
    let apps: BTreeSet<_> = collections
        .iter()
        .flat_map(|(_, package)| names(package.recommends))
        .filter(|app| !installed.contains_key(app))
        .collect();
    let policy = if apps.is_empty() {
        String::new()
    } else {
        Cmd::new("apt-cache")
            .arg("policy")
            .args(&apps)
            .env("LC_ALL", "C")
            .text()?
    };
    let mut candidates = BTreeMap::new();
    let mut name = "";
    for line in policy.lines() {
        if let Some(package) = line.strip_suffix(':').filter(|_| !line.starts_with(' ')) {
            name = package;
        } else if let Some(candidate) = line.trim().strip_prefix("Candidate: ") {
            candidates.insert(name, candidate);
        }
    }
    let failed = if apps.iter().any(|app| {
        candidates
            .get(app)
            .is_none_or(|candidate| *candidate == "(none)")
    }) {
        missing_sources(&arch)?
    } else {
        Vec::new()
    };
    for (&collection, package) in collections {
        let apps: Vec<_> = names(package.recommends).collect();
        if apps.is_empty() {
            continue;
        }
        println!("{collection}:");
        let mut vendors = BTreeMap::new();
        for repo in names(package.suggests).filter(|repo| repo.starts_with("tillyos-repo-")) {
            if let Some(vendor) = installed.get(repo) {
                vendors.extend(names(vendor.enhances).map(|app| (app.to_owned(), repo)));
                continue;
            }
            let deb = Cmd::new("apt-cache")
                .args(["show", "--no-all-versions", repo])
                .text()
                .unwrap_or_default();
            for app in deb
                .lines()
                .filter_map(|line| line.strip_prefix("Enhances: "))
                .flat_map(names)
            {
                vendors.insert(app.to_owned(), repo);
            }
        }
        for app in apps {
            let repo = vendors.get(app).copied();
            let (state, hint) = if installed.contains_key(app) {
                ("installed", String::new())
            } else if candidates.get(app).is_some_and(|value| *value != "(none)") {
                ("available", format!("sudo apt install {app}"))
            } else if let Some(repo) = repo.filter(|repo| !installed.contains_key(repo)) {
                (
                    "needs-repo",
                    format!("sudo apt install {repo} && sudo apt update"),
                )
            } else if !failed.is_empty() {
                (
                    "unknown",
                    format!(
                        "package lists missing for: {} - run sudo apt update and check its errors",
                        failed.join(" ")
                    ),
                )
            } else if let Some(name) = repo.and_then(|repo| repo.strip_prefix("tillyos-repo-")) {
                if Vendor::open(share, name)
                    .and_then(|vendor| vendor.supports(&arch))
                    .unwrap_or(false)
                {
                    (
                        "unknown",
                        format!(
                            "repository not configured: sudo tillyos-apps repo-add {name} && sudo apt update"
                        ),
                    )
                } else {
                    ("unsupported", format!("its vendor offers no {arch} build"))
                }
            } else {
                (
                    "unsupported",
                    format!("not in the configured repositories for {arch}"),
                )
            };
            println!("  {state:<12} {app:<30} {hint}");
        }
    }
    flatpak_status(share)
}

fn flatpak_ids(share: &Path) -> Result<BTreeSet<String>> {
    let mut ids = BTreeSet::new();
    let directory = share.join("flatpak");
    let files = match fs::read_dir(&directory) {
        Ok(files) => files,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(ids),
        Err(error) => return Err(error).at(&directory),
    };
    for file in files {
        let path = file.at(&directory)?.path();
        if path.extension().is_some_and(|ext| ext == "list") {
            for line in read_text(&path)?.lines() {
                let id: String = line
                    .split('#')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                if !id.is_empty() {
                    ids.insert(id);
                }
            }
        }
    }
    Ok(ids)
}

fn flatpak_status(share: &Path) -> Result<()> {
    let ids = flatpak_ids(share)?;
    if ids.is_empty() {
        return Ok(());
    }
    println!("Flathub applications:");
    if Cmd::new("flatpak").arg("--version").run().is_err() {
        println!("  Flatpak is not installed: sudo apt install flatpak, then tillyos-apps flatpak");
        return Ok(());
    }
    let have = Cmd::new("flatpak")
        .args(["list", "--app", "--columns=application"])
        .text()
        .unwrap_or_default();
    for id in ids {
        if have.lines().any(|item| item == id) {
            println!("  {:<12} {id}", "installed");
        } else {
            println!("  {:<12} {id:<30} tillyos-apps flatpak", "missing");
        }
    }
    Ok(())
}

fn flatpak_install(share: &Path, options: &[&str]) -> Result<()> {
    ensure(
        options
            .iter()
            .all(|option| matches!(*option, "--user" | "--dry-run")),
        || "Unknown flatpak option".into(),
    )?;
    let mut scope = if options.contains(&"--user") {
        "--user"
    } else {
        "--system"
    };
    let dry = options.contains(&"--dry-run");
    let arch = Cmd::new("flatpak")
        .arg("--default-arch")
        .text()
        .map_err(|_| Error::invalid("Flatpak is not installed: sudo apt install flatpak"))?;
    let ids = flatpak_ids(share)?;
    if ids.is_empty() {
        println!(
            "No installed collection has Flathub applications (they are in tillyos-apps-extra)."
        );
        return Ok(());
    }
    let mut temporary = None;
    let remotes = Cmd::new("flatpak")
        .args(["remotes", scope, "--columns=name"])
        .text()
        .unwrap_or_default();
    if !remotes.lines().any(|remote| remote == "flathub") {
        if dry {
            temporary = Some(TempDir::new("tillyos-flatpak-")?);
            scope = "--user";
        }
        let mut command =
            Cmd::new("flatpak").args(["remote-add", scope, "--if-not-exists", "flathub", FLATHUB]);
        if let Some(temp) = &temporary {
            command = command.env("FLATPAK_USER_DIR", temp.path());
        }
        command
            .run()
            .map_err(|error| Error::invalid(format!("Flathub could not be added: {error}")))?;
    }
    let arch = arch.trim();
    let mut command = Cmd::new("flatpak").args([
        "remote-ls",
        scope,
        "--app",
        &format!("--arch={arch}"),
        "--columns=application",
        "flathub",
    ]);
    if let Some(temp) = &temporary {
        command = command.env("FLATPAK_USER_DIR", temp.path());
    }
    let available = command
        .text()
        .map_err(|error| Error::invalid(format!("Flathub could not be reached: {error}")))?;
    let choices: Vec<_> = ids
        .iter()
        .filter(|id| {
            let supported = available.lines().any(|available| available == id.as_str());
            if !supported {
                println!("unsupported: {id} is not built for {arch} on Flathub");
            }
            supported
        })
        .collect();
    if dry {
        for id in choices {
            println!("would install: {id}");
        }
    } else if !choices.is_empty() {
        Cmd::new("flatpak")
            .args([
                "install",
                scope,
                "--noninteractive",
                "--or-update",
                "flathub",
            ])
            .args(choices)
            .stream()?;
    }
    Ok(())
}
