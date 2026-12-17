//! The real [`System`]: dpkg, APT and files on this computer, through the
//! workspace's command and file helpers.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil::{TempDir, replace_file};
use tillyos::process::Cmd;

use crate::install::{Command, System};
use crate::protocol::{self, Event};

pub(crate) struct Host {
    /// Report events on stdout for the window, instead of plain output.
    report: bool,
}

impl Host {
    pub(crate) fn new(report: bool) -> Self {
        Host { report }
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

impl System for Host {
    fn installed(&mut self) -> Result<BTreeSet<String>> {
        installed_packages()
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
        let mut cmd = Cmd::new(command.program).env("DEBIAN_FRONTEND", "noninteractive");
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

    fn download_dir(&mut self) -> Result<TempDir> {
        TempDir::new("tillyos-software-")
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
