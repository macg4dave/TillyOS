//! `tillyos-software install [--report] GROUP...`: install catalogue groups,
//! as root. The window runs it through pkexec with `--report` (progress
//! events on stdout, package lists refreshed first); the installer's finish
//! hook runs it for each group chosen during installation. Only catalogue
//! group ids are accepted, so the root side does nothing the catalogue (a
//! root-owned file) does not describe.
//!
//! A group installs in this order, and every step is in the catalogue:
//! its configuration files, its vendor repository, its upstream release
//! files, then its `tillyos-apps-*` package with recommendations, and
//! finally its Flatpak remote and default applications. A failed repository
//! or release marks the group incomplete but does not stop the rest, so one
//! unreachable vendor never holds back the others.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tillyos::apps::{Catalogue, Group, Release, VendorRepo};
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
    /// The installed version of `package`, if any.
    fn version(&mut self, package: &str) -> Result<Option<String>>;
    /// Whether Debian version `a` is at least `b`.
    fn version_at_least(&mut self, a: &str, b: &str) -> Result<bool>;
    fn run(&mut self, command: Command) -> Result<()>;
    fn exists(&self, path: &Path) -> bool;
    fn read(&self, path: &Path) -> Result<Option<String>>;
    /// Replace `path` atomically with a world-readable file.
    fn write(&mut self, path: &Path, contents: &str) -> Result<()>;
    /// A new private directory for downloads, removed when the value drops.
    fn download_dir(&mut self) -> Result<tillyos::fsutil::TempDir>;
    /// Where APT keeps `.sources` files.
    fn sources_dir(&mut self) -> Result<PathBuf>;
    fn report(&mut self, event: Event);
}

/// Why the request was refused before anything was installed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    NotRoot,
    NoGroups,
    UnknownGroup(String),
}

pub(crate) struct Request<'a> {
    pub(crate) groups: &'a [String],
    /// Refresh all package lists first: the window's lists may be old.
    pub(crate) refresh: bool,
    pub(crate) root: bool,
}

/// Install the requested groups. Ok(true) if every group is complete.
pub(crate) fn install(
    system: &mut dyn System,
    catalogue: &Catalogue,
    share: &Path,
    request: &Request<'_>,
) -> std::result::Result<bool, Refused> {
    if !request.root {
        return Err(Refused::NotRoot);
    }
    if request.groups.is_empty() {
        return Err(Refused::NoGroups);
    }
    let groups = request
        .groups
        .iter()
        .map(|id| {
            catalogue
                .group(id)
                .ok_or_else(|| Refused::UnknownGroup(id.clone()))
        })
        .collect::<std::result::Result<Vec<&Group>, Refused>>()?;
    system.report(Event::Started);
    if request.refresh {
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
    let mut all_complete = true;
    for (index, group) in groups.into_iter().enumerate() {
        system.report(Event::Group { index });
        let complete = GroupInstall {
            system: &mut *system,
            catalogue,
            share,
            group,
        }
        .run()
        .unwrap_or_else(|error| {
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

struct GroupInstall<'a> {
    system: &'a mut dyn System,
    catalogue: &'a Catalogue,
    share: &'a Path,
    group: &'a Group,
}

impl GroupInstall<'_> {
    /// Ok(false) if part of the group is missing afterwards.
    fn run(mut self) -> Result<bool> {
        let (group, catalogue) = (self.group, self.catalogue);
        let before = self.system.installed()?;
        let packages = group.packages_for(&before);
        self.config_files(&before)?;
        let mut complete = true;
        if let Some(name) = &group.repository {
            complete &= self.optional(|this| this.repository(name));
        }
        for release in catalogue.releases_for(group) {
            complete &= self.optional(|this| this.release(release));
        }
        self.packages(&before, &packages)?;
        let after = self.system.installed()?;
        self.system.report(Event::Step {
            step: Step::Configure,
        });
        if let Some(remote) = &group.flatpak_remote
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

    /// Run a step whose failure leaves the group incomplete without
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
        for file in &self.group.config_file {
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
        if let Some(version) = self.system.version(&release.package)?
            && self.system.version_at_least(&version, &release.version)?
        {
            return Ok(());
        }
        self.system.report(Event::Step {
            step: Step::DownloadRelease(release.package.clone()),
        });
        let directory = self.system.download_dir()?;
        let file = directory.path().join(format!("{}.deb", release.package));
        let file = file.display().to_string();
        self.system.run(Command::new(
            "/usr/lib/apt/apt-helper",
            &[
                "download-file",
                &release.url,
                &file,
                &format!("SHA256:{}", release.sha256),
            ],
        ))?;
        let mut install = Command::apt(&["install", &file]);
        install.env = release
            .environment
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        self.system.run(install)
    }

    /// The group package with its recommendations, and the desktop's extra
    /// packages. APT does not install recommendations again for a group
    /// package that is already installed, so on a retry the packages still
    /// missing are named too.
    fn packages(&mut self, before: &BTreeSet<String>, packages: &[String]) -> Result<()> {
        self.system.report(Event::Step {
            step: Step::InstallPackages,
        });
        let group_package = self.group.package_name();
        let mut command = Command::apt(&["--install-recommends", "install", &group_package]);
        for package in packages {
            let extra = !self.group.packages.contains(package);
            if extra && !before.contains(package) {
                command = command.arg(package.clone());
            }
        }
        self.system.run(command)?;
        if !before.contains(&group_package) {
            return Ok(());
        }
        let now = self.system.installed()?;
        let retry: Vec<&str> = packages
            .iter()
            .filter(|package| !now.contains(*package) && self.catalogue.release(package).is_none())
            .map(String::as_str)
            .collect();
        if retry.is_empty() {
            return Ok(());
        }
        let mut command = Command::apt(&["install"]);
        command
            .args
            .extend(retry.iter().map(|package| (*package).to_owned()));
        self.system.run(command)
    }

    fn default_apps(&mut self, installed: &BTreeSet<String>) -> Result<()> {
        let defaults: Vec<(&str, &str)> = self
            .group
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
            Refused::NotRoot => f.write_str("installing needs root"),
            Refused::NoGroups => f.write_str("no groups given"),
            Refused::UnknownGroup(id) => write!(f, "unknown group {id:?}"),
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
