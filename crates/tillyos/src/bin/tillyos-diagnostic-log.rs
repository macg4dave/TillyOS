//! Write one snapshot to the diagnostic installer volume.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const README: &str = concat!(
    "TillyOS diagnostic installer logs. Each boot-N folder is one boot.\r\n",
    "Updated every 3 seconds until the installer reboots: syslog.txt (installer\r\n",
    "and kernel), dmesg.txt, modules.txt, input.txt, xorg.txt, ps.txt, blocked.txt (stacks of\r\n",
    "processes stuck in D state), partman.txt, udebs.txt (installer components),\r\n",
    "answers.txt (package source and software answers), and from the installed\r\n",
    "system apt-term.txt, apt-history.txt and apt-sources.txt. syslog.0.txt is\r\n",
    "the older part of the syslog if it was rotated.\r\n",
);

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (destination, root) = match args.as_slice() {
        [destination] => (destination.as_path(), Path::new("/")),
        [destination, root] => (destination.as_path(), root.as_path()),
        _ => return ExitCode::FAILURE,
    };
    if !destination.is_dir() {
        return ExitCode::FAILURE;
    }
    snapshot(root, destination);
    ExitCode::SUCCESS
}

/// Copy a log beside its destination and rename it, so a cut during the copy
/// keeps the previous copy instead of a partial one.
fn replace(path: &Path, write: impl FnOnce(&Path) -> io::Result<()>) {
    let mut name = path.as_os_str().to_os_string();
    name.push(".new");
    let temporary = PathBuf::from(name);
    if write(&temporary)
        .and_then(|()| fs::rename(&temporary, path))
        .is_err()
    {
        let _ = fs::remove_file(temporary);
    }
}

/// Overwrite a generated file in place, as the shell writer did. A file that
/// stays within its clusters changes no FAT entries, only its data and size,
/// so cutting power or killing QEMU during a pass is unlikely to leave a
/// half-updated cluster chain. Replacing these files through a rename every
/// 3 seconds allocated and freed clusters on each pass (#34). A cut during
/// the write loses at most that pass of the file.
fn save(path: &Path, bytes: &[u8]) {
    if fs::read(path).is_ok_and(|previous| previous == bytes) {
        return;
    }
    let _ = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.set_len(bytes.len() as u64)
        });
}

fn copy_changed(source: &Path, destination: &Path) {
    if source.is_file()
        && !Command::new("cmp")
            .arg("-s")
            .arg(source)
            .arg(destination)
            .status()
            .is_ok_and(|status| status.success())
    {
        replace(destination, |temporary| {
            fs::copy(source, temporary).map(|_| ())
        });
    }
}

fn entries(directory: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort_unstable();
    paths
}

fn answers(questions: &str) -> String {
    // cdebconf can contain passwords and Wi-Fi credentials. Export only the
    // namespaces that control package sources and software selection.
    let mut selected = String::new();
    let mut keep = false;
    for line in questions.lines() {
        if let Some(name) = line.strip_prefix("Name: ") {
            keep = matches!(
                name.split_once('/').map(|(owner, _)| owner),
                Some(
                    "apt-setup"
                        | "pkgsel"
                        | "tasksel"
                        | "cdrom"
                        | "cdrom-detect"
                        | "mirror"
                        | "anna"
                )
            );
        }
        if keep {
            selected.push_str(line);
            selected.push('\n');
        }
        if line.is_empty() {
            keep = false;
        }
    }
    selected
}

fn blocked_processes(root: &Path) -> Vec<u8> {
    let mut output = Vec::new();
    for process in entries(&root.join("proc")) {
        let Some(pid) = process.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if pid.parse::<u32>().is_err() {
            continue;
        }
        let Ok(status) = fs::read_to_string(process.join("status")) else {
            continue;
        };
        if status
            .lines()
            .filter_map(|line| line.strip_prefix("State:"))
            .any(|state| state.split_whitespace().next() == Some("D"))
        {
            let name = fs::read_to_string(process.join("comm")).unwrap_or_default();
            output.extend(format!("== {pid} {}\n", name.trim_end()).as_bytes());
            if let Ok(stack) = fs::read(process.join("stack")) {
                output.extend(stack);
            }
        }
    }
    output
}

fn snapshot(root: &Path, destination: &Path) {
    // Write the heartbeat first so a later command that blocks is visible.
    if let Ok(uptime) = fs::read(root.join("proc/uptime")) {
        save(&destination.join("uptime.txt"), &uptime);
    }
    if let Some(volume) = destination.parent() {
        let path = volume.join("README.TXT");
        if !path.is_file() {
            save(&path, README.as_bytes());
        }
    }
    let mut modules = Vec::new();
    for path in entries(&root.join("sys/module")) {
        if let Some(name) = path.file_name() {
            modules.extend(name.to_string_lossy().as_bytes());
            modules.push(b'\n');
        }
    }
    save(&destination.join("modules.txt"), &modules);
    for (source, name) in [
        ("proc/bus/input/devices", "input.txt"),
        ("var/log/Xorg.0.log", "xorg.txt"),
        ("var/log/syslog", "syslog.txt"),
        ("var/log/syslog.0", "syslog.0.txt"),
        ("var/lib/dpkg/status", "udebs.txt"),
        ("var/log/partman", "partman.txt"),
        ("target/var/log/apt/term.log", "apt-term.txt"),
        ("target/var/log/apt/history.log", "apt-history.txt"),
    ] {
        copy_changed(&root.join(source), &destination.join(name));
    }
    if let Ok(questions) = fs::read_to_string(root.join("var/lib/cdebconf/questions.dat")) {
        save(
            &destination.join("answers.txt"),
            answers(&questions).as_bytes(),
        );
    }
    let apt = root.join("target/etc/apt");
    if apt.is_dir() {
        let mut sources = Vec::new();
        let paths = std::iter::once(apt.join("sources.list"))
            .chain(entries(&apt.join("sources.list.d")))
            .filter(|path| path.is_file());
        for path in paths {
            if let Ok(contents) = fs::read(&path) {
                let name = path.strip_prefix(root.join("target")).unwrap_or(&path);
                sources.extend(format!("== /{}\n", name.display()).as_bytes());
                sources.extend(contents);
            }
        }
        save(&destination.join("apt-sources.txt"), &sources);
    }
    for (command, name) in [("dmesg", "dmesg.txt"), ("ps", "ps.txt")] {
        if let Ok(mut output) = Command::new(command).output() {
            output.stdout.extend(output.stderr);
            save(&destination.join(name), &output.stdout);
        }
    }
    save(&destination.join("blocked.txt"), &blocked_processes(root));
    let _ = Command::new("sync").status();
}
