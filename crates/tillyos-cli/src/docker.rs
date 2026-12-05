//! Host-side Docker work for `tillyos dev test-image` and `tillyos release`:
//! output is live on the terminal, steps carry the elapsed time, and a
//! heartbeat shows the container is alive or warns that Docker stopped
//! answering (Docker Desktop hung silently for over an hour on 2026-12-04).

use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use tillyos::error::{Error, IoContext, Result};
use tillyos::process::Cmd;

/// How long Docker gets to answer a status question before it counts as hung.
const ANSWER: Duration = Duration::from_secs(20);

/// Elapsed-time stamps for progress lines.
#[derive(Clone, Copy)]
pub(crate) struct Progress {
    started: Instant,
}

impl Progress {
    pub(crate) fn new() -> Self {
        Progress {
            started: Instant::now(),
        }
    }

    fn stamp(&self) -> String {
        let seconds = self.started.elapsed().as_secs();
        format!(
            "[+{:02}:{:02}:{:02}]",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }

    /// A new step: a blank line, then the stamped heading.
    pub(crate) fn step(&self, message: &str) {
        println!("\n{} ==> {message}", self.stamp());
    }

    pub(crate) fn note(&self, message: &str) {
        println!("{} {message}", self.stamp());
    }
}

/// The Docker command line and how often running containers report in.
pub(crate) struct Docker {
    program: String,
    heartbeat: Duration,
}

impl Docker {
    pub(crate) fn new() -> Self {
        Docker {
            program: "docker".into(),
            heartbeat: Duration::from_secs(60),
        }
    }

    #[cfg(all(test, unix))]
    pub(crate) fn fake(program: &Path, heartbeat: Duration) -> Self {
        Docker {
            program: program.display().to_string(),
            heartbeat,
        }
    }

    fn cmd(&self) -> Cmd {
        Cmd::new(&self.program)
    }

    /// Fail early, with advice, when the engine is not answering.
    pub(crate) fn check_engine(&self, progress: &Progress) -> Result<()> {
        let version = self
            .cmd()
            .args([
                "version",
                "--format",
                "Docker engine {{.Server.Version}} ({{.Server.Arch}})",
            ])
            .text_within(ANSWER)
            .map_err(|error| {
                Error::invalid(format!(
                    "Docker is not responding; start or restart Docker Desktop ({error})"
                ))
            })?;
        progress.note(version.trim());
        Ok(())
    }

    /// Build one stage of docker/Dockerfile in `context` for the engine's own
    /// architecture, output shown live. Layer-cached: quick unless the
    /// Dockerfile or the tool list changed.
    pub(crate) fn build(&self, context: &Path, target: &str, tag: &str) -> Result<()> {
        self.cmd()
            .args(["build", "--progress=plain", "--target", target, "-f"])
            .arg(context.join("docker/Dockerfile"))
            .args(["-t", tag])
            .arg(context)
            .stream()
    }

    /// `docker run --name <name> <args>` in the foreground, with a heartbeat
    /// line every interval until it ends. A leftover container of the same
    /// name (from an interrupted run) is removed first.
    pub(crate) fn run_watched(&self, progress: &Progress, name: &str, args: &[&str]) -> Result<()> {
        // Absent is the usual answer; a real problem shows up in `run` below.
        self.cmd().args(["rm", "-f", name]).probe()?;
        let (stop, stopped) = mpsc::channel::<()>();
        let watcher = {
            let program = self.program.clone();
            let name = name.to_owned();
            let every = self.heartbeat;
            let progress = *progress;
            thread::spawn(move || {
                while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(every) {
                    println!("{}", heartbeat(&program, &name, &progress));
                }
            })
        };
        let result = self.cmd().args(["run", "--name", name]).args(args).stream();
        drop(stop);
        watcher
            .join()
            .map_err(|_| Error::invalid("the heartbeat thread panicked"))?;
        result
    }
}

/// One heartbeat line: the container's CPU and memory, or why there are none.
fn heartbeat(program: &str, name: &str, progress: &Progress) -> String {
    let stamp = progress.stamp();
    let stats = Cmd::new(program)
        .args([
            "stats",
            "--no-stream",
            "--format",
            "{{.CPUPerc}} CPU, {{.MemUsage}}",
            name,
        ])
        .text_within(ANSWER);
    match stats {
        Ok(usage) => format!("{stamp} ... {name} still running: {}", usage.trim()),
        Err(_) if Cmd::new(program).arg("version").text_within(ANSWER).is_ok() => {
            format!("{stamp} ... {name} is starting (no container yet)")
        }
        Err(_) => format!(
            "{stamp} !!! WARNING: Docker is not responding. Restart Docker Desktop and run again."
        ),
    }
}

/// A `-v` bind mount of a host directory. Docker on Windows takes a drive
/// path with forward slashes (as Git Bash's `pwd -W` gave), never `\\?\`.
pub(crate) fn mount(host: &Path, container: &str) -> Result<String> {
    let path = std::path::absolute(host).at(host)?;
    let text = path
        .to_str()
        .ok_or_else(|| Error::invalid(format!("{} is not valid UTF-8", path.display())))?;
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    let text = if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.to_owned()
    };
    Ok(format!("{text}:{container}"))
}

/// `path` relative to `root`, with `/` separators, for use inside a container
/// that mounts `root` as its working directory.
pub(crate) fn inside(root: &Path, path: &Path) -> Result<String> {
    let relative = path.strip_prefix(root).map_err(|_| {
        Error::invalid(format!(
            "{} is not inside {}",
            path.display(),
            root.display()
        ))
    })?;
    relative
        .components()
        .map(|component| match component {
            Component::Normal(part) => part
                .to_str()
                .ok_or_else(|| Error::invalid(format!("{} is not valid UTF-8", path.display()))),
            _ => Err(Error::invalid(format!(
                "{} is not a plain relative path",
                relative.display()
            ))),
        })
        .collect::<Result<Vec<_>>>()
        .map(|parts| parts.join("/"))
}

/// Delete `path` (a directory tree or a file) if it exists.
pub(crate) fn remove(path: &Path) -> Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match result {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        other => other.at(path),
    }
}

/// Delete the entries of `dir` whose names start with one of `prefixes`:
/// work directories that an interrupted build left behind.
pub(crate) fn remove_leftovers(dir: &Path, prefixes: &[&str]) -> Result<()> {
    let entries = match fs::read_dir(dir) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        other => other.at(dir)?,
    };
    for entry in entries {
        let entry = entry.at(dir)?;
        let name = entry.file_name();
        let leftover = name
            .to_str()
            .is_some_and(|name| prefixes.iter().any(|prefix| name.starts_with(prefix)));
        if leftover {
            remove(&entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tillyos::fsutil::TempDir;

    /// An executable POSIX sh script standing in for a host tool.
    #[cfg(unix)]
    pub(crate) fn script(dir: &Path, name: &str, body: &str) -> Result<std::path::PathBuf> {
        use std::io::Write;
        let path = dir.join(name);
        // Write the script from a child process. A file this process holds open for
        // writing is inherited by any child another test thread forks meanwhile, and
        // running the script then fails with "Text file busy" (ETXTBSY).
        let mut child = std::process::Command::new("sh")
            .args(["-c", "cat >\"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(&path)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .at(&path)?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("no piped stdin"))
            .at(&path)?;
        stdin
            .write_all(format!("#!/bin/sh\nset -eu\n{body}\n").as_bytes())
            .at(&path)?;
        drop(stdin);
        let status = child.wait().at(&path)?;
        assert!(
            status.success(),
            "writing {} failed: {status}",
            path.display()
        );
        Ok(path)
    }

    #[test]
    fn container_paths_use_forward_slashes_and_stay_inside_the_checkout() -> Result<()> {
        let root = Path::new("checkout");
        assert_eq!(
            inside(root, &root.join("build").join("images").join("x"))?,
            "build/images/x"
        );
        assert!(inside(root, Path::new("elsewhere/x")).is_err());
        assert!(mount(root, "/workspace")?.ends_with("checkout:/workspace"));
        assert!(!mount(root, "/workspace")?.starts_with(r"\\?\"));
        Ok(())
    }

    #[test]
    fn only_leftovers_with_the_given_prefixes_are_removed() -> Result<()> {
        let dir = TempDir::new("tillyos-leftovers-")?;
        for name in [".tillyos-test-a", ".installer-pending-b", "tillyos-test"] {
            fs::create_dir_all(dir.path().join(name).join("inner")).at(dir.path())?;
        }
        fs::write(dir.path().join(".tillyos-test-file"), "x").at(dir.path())?;
        remove_leftovers(dir.path(), &[".tillyos-test-", ".installer-pending-"])?;
        let mut left: Vec<_> = fs::read_dir(dir.path())
            .at(dir.path())?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .collect();
        left.sort();
        assert_eq!(left, ["tillyos-test"]);
        remove_leftovers(&dir.path().join("missing"), &[".x"])?;
        remove(&dir.path().join("tillyos-test"))?;
        remove(&dir.path().join("tillyos-test"))?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn heartbeat_reports_usage_a_starting_container_or_a_hung_engine() -> Result<()> {
        let dir = TempDir::new("tillyos-heartbeat-")?;
        let progress = Progress::new();
        for (index, (stats, version, expected)) in [
            (
                "echo '1.5% CPU, 20MiB'",
                "exit 0",
                "still running: 1.5% CPU, 20MiB",
            ),
            ("exit 1", "exit 0", "is starting (no container yet)"),
            ("exit 1", "exit 1", "WARNING: Docker is not responding"),
        ]
        .into_iter()
        .enumerate()
        {
            let fake = script(
                dir.path(),
                &format!("docker-{index}"),
                &format!(
                    "case \"$1\" in stats) {stats} ;; version) {version} ;; *) exit 2 ;; esac"
                ),
            )?;
            let line = heartbeat(&fake.display().to_string(), "box", &progress);
            assert!(line.contains(expected), "{line}");
        }
        Ok(())
    }
}
