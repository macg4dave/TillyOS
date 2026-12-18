//! The real [`System`]: dpkg, APT and files on this computer, through the
//! workspace's command and file helpers.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil::{TempDir, replace_file};
use tillyos::process::Cmd;

use crate::install::{Command, System};
use crate::protocol::{self, Event};

mod downloads;
pub(crate) struct Host {
    downloads: downloads::Pool,
    /// Report events on stdout for the window, instead of plain output.
    report: bool,
}

impl Host {
    pub(crate) fn new(report: bool) -> Self {
        Host {
            report,
            downloads: downloads::Pool::default(),
        }
    }
}

/// Installed packages, by name.
pub(crate) fn installed_packages() -> Result<BTreeSet<String>> {
    let list = Cmd::new("dpkg-query")
        .args(["-W", "-f=${db:Status-Status} ${Package}\\n"])
        .text()?;
    Ok(list
        .lines()
        .filter_map(|line| line.strip_prefix("installed "))
        .map(str::to_owned)
        .collect())
}

/// APT dates each index as the server does. Use directory timestamps
/// for age, but don't mistake a cache clean or partial download for a
/// successful refresh.
pub(crate) fn lists_are_fresh(lists: &Path, age: Duration) -> bool {
    let recent = [lists.to_owned(), lists.join("partial")]
        .iter()
        .filter_map(|dir| std::fs::metadata(dir).ok()?.modified().ok())
        .max()
        .is_some_and(|time| {
            SystemTime::now()
                .duration_since(time)
                .is_ok_and(|elapsed| elapsed < age)
        });
    recent
        && std::fs::read_dir(lists).is_ok_and(|mut entries| {
            entries.any(|entry| {
                let Ok(entry) = entry else { return false };
                let name = entry.file_name();
                let name = name.to_string_lossy();
                // Debian stores Packages uncompressed or with a compression suffix.
                matches!(
                    name.rsplit_once("_Packages"),
                    Some((_, "" | ".lz4" | ".gz" | ".xz" | ".bz2" | ".zst" | ".lzma"))
                ) && entry.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
            })
        })
}

/// Package names from `apt-get --simulate remove` (`Remv NAME [...]`).
pub(crate) fn simulated_removals(plan: &str) -> BTreeSet<String> {
    plan.lines()
        .filter_map(|line| {
            line.strip_prefix("Remv ")
                .or_else(|| line.strip_prefix("Purg "))
        })
        .filter_map(|rest| rest.split_whitespace().next())
        // Keep APT's architecture qualifier all the way to dpkg --remove.
        // Two architectures of the same library can be installed together.
        .map(str::to_owned)
        .collect()
}

/// Protect Debian's base system and packages marked Protected by dpkg.
pub(crate) fn base_from_query(list: &str) -> BTreeSet<String> {
    list.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let (package, essential, priority) = (fields.next()?, fields.next()?, fields.next()?);
            let base = essential == "yes"
                || fields.next() == Some("yes")
                || matches!(priority, "required" | "important" | "standard");
            base.then(|| package.to_owned())
        })
        .collect()
}

impl System for Host {
    fn installed(&mut self) -> Result<BTreeSet<String>> {
        installed_packages()
    }

    fn base_packages(&mut self, packages: &[String]) -> Result<BTreeSet<String>> {
        if packages.is_empty() {
            return Ok(BTreeSet::new());
        }
        // Candidates come from installed packages. A partial answer cannot
        // establish that the missing packages are safe to remove.
        let list = Cmd::new("dpkg-query")
            .args([
                "-W",
                "-f=${Package}\\t${Essential}\\t${Priority}\\t${Protected}\\n",
            ])
            .args(packages)
            .text()?;
        let mut base = base_from_query(&list);
        // dpkg's Package field omits the architecture. Protect qualified
        // requests too, without changing the removal target.
        for package in packages {
            if let Some((name, _)) = package.split_once(':')
                && base.contains(name)
            {
                base.insert(package.clone());
            }
        }
        Ok(base)
    }

    fn removal_plan(&mut self, packages: &[String]) -> Result<BTreeSet<String>> {
        let plan = Cmd::new("apt-get")
            .args([
                "--simulate",
                "-q",
                "-o",
                "APT::Get::AutomaticRemove=false",
                "remove",
            ])
            .args(packages)
            .env("LC_ALL", "C")
            .text()?;
        Ok(simulated_removals(&plan))
    }

    fn autoremovable(&mut self) -> Result<BTreeSet<String>> {
        let plan = Cmd::new("apt-get")
            .args(["--simulate", "-q", "autoremove"])
            .env("LC_ALL", "C")
            .text()?;
        Ok(simulated_removals(&plan))
    }

    fn version(&mut self, package: &str) -> Result<Option<String>> {
        // dpkg-query fails for a package it has never seen: not installed.
        let output = Cmd::new("dpkg-query")
            .args(["-W", "-f=${db:Status-Status} ${Version}", package])
            .capture()?;
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(text
            .strip_prefix("installed ")
            .map(|version| version.trim().to_owned()))
    }

    fn version_at_least(&mut self, a: &str, b: &str) -> Result<bool> {
        match Cmd::new("dpkg")
            .args(["--compare-versions", a, "ge", b])
            .probe()?
        {
            (0, _) => Ok(true),
            (1, _) => Ok(false),
            (_, stderr) => Err(Error::invalid(format!(
                "dpkg --compare-versions: {}",
                stderr.trim()
            ))),
        }
    }

    fn run(&mut self, command: Command) -> Result<()> {
        // The C locale, so the window can recognise the messages (problem.rs).
        let mut cmd = Cmd::new(command.program)
            .env("DEBIAN_FRONTEND", "noninteractive")
            .env("LC_ALL", "C.UTF-8");
        // APT's machine-readable progress, on stdout with its messages.
        let apt = command.program == "apt-get";
        if self.report && apt {
            cmd = cmd.args(["-o", "APT::Status-Fd=1"]);
        }
        cmd = cmd.args(&command.args);
        for (key, value) in &command.env {
            cmd = cmd.env(key, value);
        }
        if !self.report {
            return cmd.stream();
        }
        cmd.each_line(|line| {
            let event = if apt {
                protocol::apt_status(line)
            } else {
                Event::Output {
                    line: line.to_owned(),
                }
            };
            emit(&event);
        })
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn read(&self, path: &Path) -> Result<Option<String>> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).at(path),
        }
    }

    fn write(&mut self, path: &Path, contents: &str) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        replace_file(path, contents)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).at(path)?;
        }
        Ok(())
    }

    fn prefetch(&mut self, releases: Vec<tillyos::apps::Release>) {
        self.downloads = downloads::Pool::start(releases, self.report);
    }

    fn fetch(&mut self, release: &tillyos::apps::Release) -> Result<TempDir> {
        self.downloads.take(release, self.report)
    }

    fn sources_dir(&mut self) -> Result<PathBuf> {
        let shell = Cmd::new("apt-config")
            .args(["shell", "DIR", "Dir::Etc::sourceparts/d"])
            .text()?;
        shell
            .trim()
            .strip_prefix("DIR='")
            .and_then(|value| value.strip_suffix('\''))
            .map(PathBuf::from)
            .ok_or_else(|| Error::invalid(format!("apt-config: unexpected answer {shell:?}")))
    }

    fn report(&mut self, event: Event) {
        if self.report {
            emit(&event);
        } else if let Event::Output { line } = event {
            eprintln!("{line}");
        }
    }
}

fn emit(event: &Event) {
    let mut out = std::io::stdout().lock();
    // The window reads until the pipe closes; a closed pipe means it is gone
    // and the installation carries on without it.
    let _ = writeln!(out, "{}", event.to_line()).and_then(|()| out.flush());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removal_plans_are_read() {
        let plan = "NOTE: This is only a simulation!\nRemv vlc [3.0.21-1]\n\
                    Remv task-gnome-desktop:arm64 [3.80]\nPurg x [1]\nInst y (1 Debian)\n";
        assert_eq!(
            simulated_removals(plan),
            BTreeSet::from(["task-gnome-desktop:arm64".into(), "vlc".into(), "x".into()])
        );
    }

    #[test]
    fn only_recent_nonempty_package_indexes_skip_refresh() -> Result<()> {
        let dir = TempDir::new("tillyos-software-lists-")?;
        let hour = Duration::from_secs(3600);
        let lists = dir.path();
        assert!(!lists_are_fresh(lists, hour));
        let partial = lists.join("partial");
        std::fs::create_dir(&partial).at(&partial)?;
        let name = "debian_dists_trixie_main_binary-arm64_Packages";
        std::fs::write(partial.join(name), "incomplete").at(&partial)?;
        std::fs::write(lists.join("debian_dists_trixie_InRelease"), "release").at(lists)?;
        std::fs::write(lists.join(name), "").at(lists)?;
        assert!(!lists_are_fresh(lists, hour));
        std::fs::write(lists.join(name), "Package: vlc\n").at(lists)?;
        assert!(lists_are_fresh(dir.path(), hour));
        std::fs::rename(lists.join(name), lists.join(format!("{name}.lz4"))).at(lists)?;
        assert!(lists_are_fresh(lists, hour));
        assert!(!lists_are_fresh(dir.path(), Duration::ZERO));
        assert!(!lists_are_fresh(&dir.path().join("missing"), hour));
        Ok(())
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn partial_base_query_is_an_error() -> Result<()> {
        let mut host = Host::new(false);
        assert!(host.base_packages(&["dpkg".into()])?.contains("dpkg"));
        let arch = Cmd::new("dpkg").arg("--print-architecture").text()?;
        let qualified = format!("dpkg:{}", arch.trim());
        assert!(
            host.base_packages(std::slice::from_ref(&qualified))?
                .contains(&qualified)
        );
        assert!(
            host.base_packages(&["dpkg".into(), "tillyos-missing-test-package".into()])
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn base_packages_are_essential_protected_or_prioritised() {
        let list = "wget\tno\tstandard\tno\n\
                    curl\tno\toptional\tno\n\
                    e2fsprogs\tyes\toptional\tno\n\
                    kmod\tno\timportant\tno\n\
                    boot-helper\tno\toptional\tyes\n";
        assert_eq!(
            base_from_query(list),
            BTreeSet::from([
                "boot-helper".into(),
                "e2fsprogs".into(),
                "kmod".into(),
                "wget".into()
            ])
        );
    }
}
