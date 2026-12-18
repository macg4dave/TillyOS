//! `tillyos-software install|remove [--report] APP...`: install or remove
//! catalogue apps, as root. The window runs it through pkexec with
//! `--report` (progress events on stdout; when installing, package lists
//! refreshed first). Only catalogue app ids are accepted, so the
//! root side does nothing the catalogue (a root-owned file) does not
//! describe.
//!
//! An app installs in this order, and every step is in the catalogue: its
//! configuration files, its vendor repository, its upstream release files,
//! then its `tillyos-apps-*` package with recommendations, and finally its
//! Flatpak remote and default applications. A failed repository or release
//! marks the app incomplete but does not stop the rest, so one unreachable
//! vendor never holds back the others.
//!
//! Removing takes away the app's own packages and its `tillyos-apps-*`
//! package, and nothing else: packages that belong to Debian's base system
//! stay, APT first checks that no other package would go with them, and
//! dpkg, which never removes a package that is not named, does the removal.
//! Dependencies the removal leaves needed by nothing go too, as `apt
//! autoremove` would remove them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tillyos::apps::{App, Catalogue, Release, VendorRepo, is_protected};
use tillyos::error::{Error, Result};

use crate::mimeapps;
use crate::protocol::{Event, Step};

/// A command for the system to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command {
    pub(crate) program: &'static str,
    pub(crate) args: Vec<String>,
    pub(crate) env: Vec<(String, String)>,
}

impl Command {
    fn new(program: &'static str, args: &[&str]) -> Self {
        Command {
            program,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: Vec::new(),
        }
    }

    pub(crate) fn download(release: &Release, file: &Path) -> Self {
        Self::new(
            "/usr/lib/apt/apt-helper",
            &[
                "download-file",
                &release.url,
                &file.to_string_lossy(),
                &format!("SHA256:{}", release.sha256),
                "-o",
                "Acquire::https::Timeout=30",
            ],
        )
    }

    /// apt-get, unattended and quick to give up on an unreachable server.
    fn apt(args: &[&str]) -> Self {
        let mut command = Command::new(
            "apt-get",
            &[
                "-y",
                "--no-remove",
                "-o",
                "Acquire::Retries=1",
                "-o",
                "Acquire::https::Timeout=30",
            ],
        );
        command
            .args
            .extend(args.iter().map(|arg| (*arg).to_owned()));
        command
    }

    fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }
}

/// What installing needs from the computer. [`crate::system::Host`] is the
/// real one; the tests record what would happen.
pub(crate) trait System {
    fn installed(&mut self) -> Result<BTreeSet<String>>;
    /// Which of `packages` belong to Debian's base system: essential, protected or of
    /// required, important or standard priority.
    fn base_packages(&mut self, packages: &[String]) -> Result<BTreeSet<String>>;
    /// Every package APT would remove to remove `packages`.
    fn removal_plan(&mut self, packages: &[String]) -> Result<BTreeSet<String>>;
    /// The packages `apt autoremove` would remove now: installed only as
    /// dependencies, and needed by nothing any more.
    fn autoremovable(&mut self) -> Result<BTreeSet<String>>;
    /// The installed version of `package`, if any.
    fn version(&mut self, package: &str) -> Result<Option<String>>;
    /// Whether Debian version `a` is at least `b`.
    fn version_at_least(&mut self, a: &str, b: &str) -> Result<bool>;
    fn run(&mut self, command: Command) -> Result<()>;
    fn exists(&self, path: &Path) -> bool;
    fn read(&self, path: &Path) -> Result<Option<String>>;
    /// Replace `path` atomically with a world-readable file.
    fn write(&mut self, path: &Path, contents: &str) -> Result<()>;
    fn prefetch(&mut self, releases: Vec<Release>);
    fn fetch(&mut self, release: &Release) -> Result<tillyos::fsutil::TempDir>;
    /// Where APT keeps `.sources` files.
    fn sources_dir(&mut self) -> Result<PathBuf>;
    fn report(&mut self, event: Event);
}

/// Why the request was refused before anything was done.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    NotRoot,
    NoApps,
    UnknownApp(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Install,
    Remove,
}

pub(crate) struct Request<'a> {
    pub(crate) action: Action,
    pub(crate) apps: &'a [String],
    /// Refresh all package lists before installing: they may be old.
    pub(crate) refresh: bool,
    pub(crate) root: bool,
}

/// Install or remove the requested apps. Ok(true) if every app is complete:
/// all installed, or all removed.
pub(crate) fn run(
    system: &mut dyn System,
    catalogue: &Catalogue,
    share: &Path,
    request: &Request<'_>,
) -> std::result::Result<bool, Refused> {
    if !request.root {
        return Err(Refused::NotRoot);
    }
    if request.apps.is_empty() {
        return Err(Refused::NoApps);
    }
    let apps = request
        .apps
        .iter()
        .map(|id| {
            catalogue
                .app(id)
                .ok_or_else(|| Refused::UnknownApp(id.clone()))
        })
        .collect::<std::result::Result<Vec<&App>, Refused>>()?;
    system.report(Event::Started);
    if request.refresh && request.action == Action::Install {
        system.report(Event::Step {
            step: Step::RefreshLists,
        });
        // Out-of-date lists for one source must not stop the others.
        if let Err(error) = system.run(Command::apt(&["update"])) {
            system.report(Event::Output {
                line: error.to_string(),
            });
        }
    }
    if request.action == Action::Install {
        let mut seen = BTreeSet::new();
        let releases = apps
            .iter()
            .flat_map(|app| catalogue.releases_for(app))
            .filter(|release| seen.insert(&release.package))
            .filter(|release| matches!(up_to_date(system, release), Ok(false)))
            .cloned()
            .collect();
        system.prefetch(releases);
    }
    let mut all_complete = true;
    for (index, app) in apps.into_iter().enumerate() {
        system.report(Event::App { index });
        let outcome = match request.action {
            Action::Install => AppInstall {
                system: &mut *system,
                catalogue,
                share,
                app,
            }
            .run(),
            Action::Remove => remove(&mut *system, app, index),
        };
        let complete = outcome.unwrap_or_else(|error| {
            system.report(Event::Output {
                line: error.to_string(),
            });
            false
        });
        system.report(Event::Finished { index, complete });
        all_complete &= complete;
    }
    Ok(all_complete)
}

/// Remove the app's packages that are installed and not part of the base
/// system, with its `tillyos-apps-*` package. Ok(false), with a
/// [`Event::Blocked`], if that would take any other package with it.
fn remove(system: &mut dyn System, app: &App, index: usize) -> Result<bool> {
    let installed = system.installed()?;
    // Match the packages used by the card and installation. A different
    // desktop's client may have been installed independently.
    let mut candidates = app.packages_for(&installed);
    candidates.retain(|package| installed.contains(package));
    let base = system.base_packages(&candidates)?;
    let mut targets: Vec<String> = candidates
        .iter()
        .filter(|package| !base.contains(*package))
        .cloned()
        .collect();
    let mut seen = BTreeSet::new();
    targets.retain(|package| seen.insert(package.clone()));
    if targets.is_empty() && !candidates.is_empty() {
        // Nothing of its own to remove: what is installed is the system's.
        system.report(Event::Blocked {
            index,
            packages: Vec::new(),
        });
        return Ok(false);
    }
    let meta = app.package_name();
    if installed.contains(&meta) {
        targets.push(meta);
    }
    if targets.is_empty() {
        return Ok(true);
    }
    let others: Vec<String> = system
        .removal_plan(&targets)?
        .into_iter()
        .filter(|package| !targets.contains(package))
        .collect();
    if !others.is_empty() {
        system.report(Event::Output {
            line: format!("Removing these would also remove: {}", others.join(" ")),
        });
        system.report(Event::Blocked {
            index,
            packages: others,
        });
        return Ok(false);
    }
    system.report(Event::Step {
        step: Step::RemovePackages,
    });
    let orphans = system.autoremovable()?;
    let mut command = Command::new("dpkg", &["--remove"]);
    command.args.extend(targets.iter().cloned());
    system.run(command)?;
    remove_new_orphans(system, &orphans);
    let after = system.installed()?;
    let left: Vec<&str> = targets
        .iter()
        .filter(|package| after.contains(*package))
        .map(String::as_str)
        .collect();
    if !left.is_empty() {
        system.report(Event::Output {
            line: format!("Still installed: {}", left.join(" ")),
        });
    }
    Ok(left.is_empty())
}

/// Remove the dependencies the removal left needed by nothing, as `apt
/// autoremove` would, but only those: what was already unneeded before
/// stays for the administrator to decide. Failing here leaves the app
/// removed, so it only reports.
fn remove_new_orphans(system: &mut dyn System, before: &BTreeSet<String>) {
    let cleanup = |system: &mut dyn System| -> Result<()> {
        let candidates: Vec<String> = system
            .autoremovable()?
            .into_iter()
            .filter(|package| !before.contains(package) && !is_protected(package))
            .collect();
        let base = system.base_packages(&candidates)?;
        let orphans: Vec<String> = candidates
            .into_iter()
            .filter(|package| !base.contains(package))
            .collect();
        if orphans.is_empty() {
            return Ok(());
        }
        let mut command = Command::new("dpkg", &["--remove"]);
        command.args.extend(orphans);
        system.run(command)
    };
    if let Err(error) = cleanup(system) {
        system.report(Event::Output {
            line: format!("Unneeded dependencies stay installed: {error}"),
        });
    }
}

fn up_to_date(system: &mut dyn System, release: &Release) -> Result<bool> {
    match system.version(&release.package)? {
        Some(version) => system.version_at_least(&version, &release.version),
        None => Ok(false),
    }
}

struct AppInstall<'a> {
    system: &'a mut dyn System,
    catalogue: &'a Catalogue,
    share: &'a Path,
    app: &'a App,
}

impl AppInstall<'_> {
    /// Ok(false) if part of the app is missing afterwards.
    fn run(mut self) -> Result<bool> {
        let (app, catalogue) = (self.app, self.catalogue);
        let before = self.system.installed()?;
        let packages: Vec<_> = crate::components(catalogue, app)
            .flat_map(|part| part.packages_for(&before))
            .collect();
        self.config_files(&before)?;
        let mut complete = true;
        if let Some(name) = &app.repository {
            complete &= self.optional(|this| this.repository(name));
        }
        for release in catalogue.releases_for(app) {
            complete &= self.optional(|this| this.release(release));
        }
        let after = self.packages(&before, &packages)?;
        self.system.report(Event::Step {
            step: Step::Configure,
        });
        if let Some(remote) = &app.flatpak_remote
            && after.contains("flatpak")
        {
            self.system.run(Command::new(
                "flatpak",
                &[
                    "remote-add",
                    "--system",
                    "--if-not-exists",
                    &remote.name,
                    &remote.url,
                ],
            ))?;
        }
        self.default_apps(&after)?;
        let missing: Vec<&str> = packages
            .iter()
            .filter(|package| !after.contains(*package))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            self.system.report(Event::Output {
                line: format!("Not installed: {}", missing.join(" ")),
            });
        }
        Ok(complete && missing.is_empty())
    }

    /// Run a step whose failure leaves the app incomplete without
    /// stopping it. False if it failed.
    fn optional(&mut self, step: impl FnOnce(&mut Self) -> Result<()>) -> bool {
        match step(self) {
            Ok(()) => true,
            Err(error) => {
                self.system.report(Event::Output {
                    line: error.to_string(),
                });
                false
            }
        }
    }

    fn config_files(&mut self, installed: &BTreeSet<String>) -> Result<()> {
        for file in &self.app.config_file {
            let skip = file
                .unless_installed
                .as_ref()
                .is_some_and(|package| installed.contains(package));
            if !skip && !self.system.exists(&file.path) {
                self.system.write(&file.path, &file.contents)?;
            }
        }
        Ok(())
    }

    /// Add the vendor repository and read its package list, and only its
    /// own: the other sources' lists stay as they are.
    fn repository(&mut self, name: &str) -> Result<()> {
        self.system.report(Event::Step {
            step: Step::AddRepository(name.to_owned()),
        });
        self.system
            .run(Command::apt(&["install", &format!("tillyos-repo-{name}")]))?;
        let vendor = VendorRepo::open(self.share, name)?;
        let sources = self.system.sources_dir()?.join(vendor.get("sources")?);
        // tillyos-repo-* writes nothing if this architecture has no build
        // or the computer already has a source for the repository.
        if !self.system.exists(&sources) {
            return Ok(());
        }
        self.system.run(Command::apt(&[
            "-o",
            &format!("Dir::Etc::sourcelist={}", sources.display()),
            "-o",
            "Dir::Etc::sourceparts=-",
            "-o",
            "APT::Get::List-Cleanup=false",
            "-o",
            "APT::Update::Error-Mode=any",
            "update",
        ]))
    }

    /// Download and install a pinned release file, unless the installed
    /// version is the same or newer.
    fn release(&mut self, release: &Release) -> Result<()> {
        if up_to_date(self.system, release)? {
            return Ok(());
        }
        self.system.report(Event::Step {
            step: Step::DownloadRelease(release.package.clone()),
        });
        let directory = self.system.fetch(release)?;
        let file = directory.path().join(format!("{}.deb", release.package));
        let file = file.display().to_string();
        self.system.report(Event::Step {
            step: Step::InstallPackages,
        });
        let mut install = Command::apt(&["install", &file]);
        install.env = release
            .environment
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        self.system.run(install)
    }

    /// The app's package with its recommendations, and the desktop's extra
    /// packages. APT does not install recommendations again for an app
    /// package that is already installed, so on a retry the packages still
    /// missing are named too.
    fn packages(
        &mut self,
        before: &BTreeSet<String>,
        packages: &[String],
    ) -> Result<BTreeSet<String>> {
        self.system.report(Event::Step {
            step: Step::InstallPackages,
        });
        let app_package = self.app.package_name();
        let mut command = Command::apt(&["--install-recommends", "install", &app_package]);
        // APT pulls in the included collections through Depends. Naming
        // their ordinary packages here would mark them manually installed.
        for part in crate::components(self.catalogue, self.app).filter(|p| !p.desktop.is_empty()) {
            for package in part.packages_for(before) {
                if !part.packages.contains(&package) && !before.contains(&package) {
                    command = command.arg(package);
                }
            }
        }
        self.system.run(command)?;
        let now = self.system.installed()?;
        if !before.contains(&app_package) {
            return Ok(now);
        }
        let missing: Vec<_> = packages
            .iter()
            .filter(|package| !now.contains(*package) && self.catalogue.release(package).is_none())
            .cloned()
            .collect();
        if missing.is_empty() {
            return Ok(now);
        }
        let mut retry = Command::apt(&["install"]);
        retry.args.extend(missing);
        self.system.run(retry)?;
        self.system.installed()
    }

    fn default_apps(&mut self, installed: &BTreeSet<String>) -> Result<()> {
        let defaults: Vec<(&str, &str)> = self
            .app
            .default_app
            .iter()
            .filter(|app| installed.contains(&app.package))
            .flat_map(|app| {
                app.types
                    .iter()
                    .map(|mime| (mime.as_str(), app.desktop_file.as_str()))
            })
            .collect();
        if defaults.is_empty() {
            return Ok(());
        }
        let path = Path::new(mimeapps::PATH);
        let current = self.system.read(path)?.unwrap_or_default();
        if let Some(updated) = mimeapps::with_defaults(&current, &defaults) {
            self.system.write(path, &updated)?;
        }
        Ok(())
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::NotRoot => f.write_str("installing and removing need root"),
            Refused::NoApps => f.write_str("no apps given"),
            Refused::UnknownApp(id) => write!(f, "unknown app {id:?}"),
        }
    }
}

impl From<Refused> for Error {
    fn from(refused: Refused) -> Self {
        Error::invalid(refused.to_string())
    }
}

#[cfg(test)]
mod tests;
