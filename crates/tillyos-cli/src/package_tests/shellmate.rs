use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil::{TempDir, copy_tree, path_occupied, read_text, sha256_file, write};
use tillyos::process::Cmd;

use super::{
    ArchiveKey, apt, apt_update, arch, archive_tools, assert, changed_version, configure_archive,
    installed, package, select_archive, version,
};

const ROOT: &str = "/usr/share/shellmate";
const DEFAULT: &str = "/etc/default/shellmate";
const BASHRC: &str = "/etc/bash.bashrc";
const DIST: &str = "/etc/bash.bashrc.distrib";
const PROFILE: &str = "/usr/share/shellmate/shellmate.bash";
const REPORT: &str = r#"echo "${SHELLMATE_SYSTEM:-none}""#;
const PERSONAL: [&str; 4] = [
    "/etc/skel/.bashrc",
    "/etc/skel/.profile",
    "/home/alice/.bashrc",
    "/home/alice/.profile",
];

fn run_as(user: &str, vars: &[&str]) -> Result<Cmd> {
    let account = Cmd::new("getent").args(["passwd", user]).text()?;
    let home = account
        .split(':')
        .nth(5)
        .ok_or_else(|| Error::invalid(format!("Unknown test user {user}")))?;
    Ok(Cmd::new("runuser")
        .args(["-u", user, "--", "env", "-i"])
        .arg(format!("HOME={home}"))
        .arg(format!("USER={user}"))
        .arg(format!("LOGNAME={user}"))
        .args([
            "TERM=xterm-256color",
            "LANG=C.UTF-8",
            "PATH=/usr/local/bin:/usr/bin:/bin",
        ])
        .args(vars))
}

fn launch(
    user: &str,
    vars: &[&str],
    arguments: &[&str],
    expected: &str,
    clean: bool,
) -> Result<()> {
    let result = run_as(user, vars)?.arg("bash").args(arguments).capture()?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    let output = String::from_utf8_lossy(&result.stdout);
    assert(
        result.status.success() && output.trim_end() == expected,
        format!(
            "Bash as {user} {arguments:?} expected {expected:?}; stdout {output:?}; stderr {stderr:?}"
        ),
    )?;
    if clean {
        for line in stderr.lines().filter(|line| {
            !line.contains("cannot set terminal process group")
                && !line.contains("no job control in this shell")
        }) {
            let lower = line.to_ascii_lowercase();
            assert(
                ![
                    "error",
                    "not found",
                    "no such file",
                    "unexpected",
                    "shellmate:",
                    "warning",
                ]
                .iter()
                .any(|text| lower.contains(text)),
                format!("Bash emitted an error as {user}: {line}"),
            )?;
        }
    }
    Ok(())
}

fn session(user: &str, vars: &[&str], options: &[&str], expected: &str) -> Result<()> {
    let mut args = options.to_vec();
    args.extend(["-i", "-c", REPORT]);
    launch(user, vars, &args, expected, true)
}

fn add_user(name: &str) -> Result<()> {
    Cmd::new("useradd")
        .args(["-m", "-s", "/bin/bash", name])
        .run()
}

fn append(path: &Path, text: &str) -> Result<()> {
    OpenOptions::new()
        .append(true)
        .open(path)
        .at(path)?
        .write_all(text.as_bytes())
        .at(path)
}

fn diversion() -> Result<String> {
    Cmd::new("dpkg-divert").arg("--list").text()
}

pub(super) fn run(packages: &Path) -> Result<()> {
    assert(
        arch()? == "arm64",
        "ShellMate lifecycle verification requires ARM64",
    )?;
    let deb = package(packages, "shellmate", "all")?;
    let package_version = crate::package::field(&deb, "Version")?;
    assert(
        crate::package::field(&deb, "Architecture")? == "all",
        "ShellMate must be architecture-independent",
    )?;
    archive_tools()?;
    let key = ArchiveKey::new("TillyOS ShellMate test archive")?;
    let archive = Path::new("/srv/archive");
    key.build(packages, archive, "")?;
    configure_archive(archive)?;
    assert(
        Cmd::new("apt-cache")
            .args(["policy", "shellmate"])
            .text()?
            .contains(&format!("Candidate: {package_version}")),
        "Packaged ShellMate is unavailable through the signed archive",
    )?;

    let original = sha256_file(Path::new(BASHRC))?;
    add_user("alice")?;
    append(
        Path::new("/home/alice/.bashrc"),
        "PS1='alice> '\nalias ls='ls --alice'\nALICE_BASHRC=1\n",
    )?;
    Cmd::new("useradd")
        .args(["-r", "-m", "-d", "/var/lib/svc", "-s", "/bin/bash", "svc"])
        .run()?;
    let fingerprints = || {
        PERSONAL
            .iter()
            .map(|file| sha256_file(Path::new(file)))
            .collect::<Result<Vec<_>>>()
    };
    let before = fingerprints()?;
    apt().args(["install", "-y", "-qq", "shellmate"]).stream()?;
    assert(installed("shellmate"), "ShellMate was not installed")?;
    for tool in ["curl", "iproute2", "procps", "unzip", "xz-utils"] {
        assert(
            installed(tool) || installed("wget"),
            format!("Missing recommended tool {tool}"),
        )?;
    }
    let intact_diversion = || -> Result<bool> {
        Ok(Path::new(BASHRC).is_symlink() && sha256_file(Path::new(DIST))? == original)
    };
    assert(
        intact_diversion()? && diversion()?.contains("to /etc/bash.bashrc.distrib by shellmate"),
        "Debian's Bash startup file was not diverted intact",
    )?;
    assert(
        !Path::new(ROOT).join("scripts").exists(),
        "Standalone installer scripts are packaged",
    )?;
    let note = read_text(&Path::new(ROOT).join("PACKAGED"))?;
    assert(
        note.starts_with("TillyOS (apt): "),
        "Missing downstream PACKAGED note",
    )?;
    let commit_text = read_text(&Path::new(ROOT).join("COMMIT"))?;
    let commit = commit_text.trim();
    let files = Cmd::new("dpkg-deb")
        .arg("--fsys-tarfile")
        .arg(&deb)
        .output()?;
    let changelog = Cmd::new("tar")
        .args(["-xO", "./usr/share/doc/shellmate/changelog.Debian.gz"])
        .stdin(files)
        .output()?;
    let changelog = Cmd::new("gzip").arg("-dc").stdin(changelog).text()?;
    assert(
        !commit.is_empty() && changelog.contains(&format!("Upstream commit {commit}.")),
        "Installed COMMIT differs from the package changelog",
    )?;
    let mode = |file: &str| {
        let path = Path::new(ROOT).join("profile.d").join(file);
        fs::metadata(&path)
            .at(&path)
            .map(|metadata| metadata.permissions().mode() & 0o111)
    };
    assert(
        mode("sysinfo.sh")? != 0 && mode("10-common.sh")? == 0,
        "Incorrect module executable modes",
    )?;
    assert(
        run_as("alice", &[])?
            .args(["/usr/share/shellmate/profile.d/sysinfo.sh", "--kv"])
            .text()?
            .lines()
            .any(|line| line.starts_with("os=Linux")),
        "The packaged sysinfo module did not run directly",
    )?;

    add_user("bob")?;
    session("alice", &[], &[], ROOT)?;
    launch(
        "alice",
        &[],
        &[
            "-i",
            "-c",
            r#"declare -F sysinfo netinfo extract jdir motd shellmate_doctor >/dev/null &&
        echo "$PS1|$(alias ls)|$ALICE_BASHRC""#,
        ],
        "alice> |alias ls='ls --alice'|1",
        true,
    )?;
    let doctor = run_as("alice", &[])?
        .args([
            "bash",
            "-i",
            "-c",
            r#"echo "$SHELLMATE_PACKAGED_ROOT"; shellmate_doctor"#,
        ])
        .text()?;
    assert(
        doctor.lines().next() == Some(ROOT)
            && doctor
                .lines()
                .any(|line| line.starts_with("packaged=TillyOS (apt)")),
        "shellmate_doctor did not report the distribution package",
    )?;
    session("bob", &[], &[], ROOT)?;
    session("alice", &[], &["-l"], ROOT)?;
    session("root", &[], &[], "none")?;
    session("svc", &[], &[], "none")?;
    session("root", &["SHELLMATE=0"], &[], "none")?;
    session("root", &["SHELLMATE=1"], &[], ROOT)?;
    let noninteractive = r#"echo "${SHELLMATE_SYSTEM:-none}"; declare -F sysinfo || true"#;
    launch("alice", &["PS1=$ "], &["-c", noninteractive], "none", true)?;
    launch(
        "alice",
        &["PS1=$ "],
        &["-l", "-c", noninteractive],
        "none",
        true,
    )?;
    let script = Path::new("/tmp/tillyos-shellmate-test.sh");
    write(script, format!("{REPORT}\n"))?;
    launch(
        "alice",
        &[],
        &["/tmp/tillyos-shellmate-test.sh"],
        "none",
        true,
    )?;
    session("alice", &[], &["--posix"], "none")?;
    session("alice", &["TERM=dumb"], &[], "none")?;

    session("alice", &["SHELLMATE=0"], &[], "none")?;
    for (name, action) in [
        (
            "alice",
            "mkdir -p ~/.config/shellmate && touch ~/.config/shellmate/disabled",
        ),
        (
            "bob",
            "mkdir -p ~/.config/shellmate && touch ~/.config/shellmate/enabled",
        ),
    ] {
        run_as(name, &[])?.args(["bash", "-c", action]).run()?;
    }
    session("alice", &[], &[], "none")?;
    session("alice", &["SHELLMATE=1"], &[], ROOT)?;
    run_as("alice", &[])?
        .args(["bash", "-c", "rm ~/.config/shellmate/disabled"])
        .run()?;
    session("alice", &[], &[], ROOT)?;
    let defaults = read_text(Path::new(DEFAULT))?;
    write(
        Path::new(DEFAULT),
        defaults.replace("SHELLMATE_DEFAULT=enabled", "SHELLMATE_DEFAULT=disabled"),
    )?;
    session("alice", &[], &[], "none")?;
    session("bob", &[], &[], ROOT)?;
    write(Path::new(DEFAULT), defaults)?;
    add_user("dave")?;
    let personal = Path::new("/home/dave/.shellmate");
    copy_tree(
        &Path::new(ROOT).join("profile.d"),
        &personal.join("profile.d"),
    )?;
    fs::copy(Path::new(ROOT).join("VERSION"), personal.join("VERSION")).at(personal)?;
    fs::copy(PROFILE, personal.join(".bash_profile")).at(personal)?;
    std::os::unix::fs::symlink(personal.join(".bash_profile"), "/home/dave/.bash_profile")
        .at(personal)?;
    Cmd::new("chown")
        .args(["-R", "dave:", "/home/dave"])
        .run()?;
    session("dave", &[], &[], "none")?;

    apt()
        .args(["install", "-y", "-qq", "--no-install-recommends", "make"])
        .stream()?;
    // The test user must be able to traverse the source directory.
    let upstream = TempDir::new_in(Path::new("/tmp"), "tillyos-upstream-shellmate-")?;
    let source = upstream.path().join("source.tar.gz");
    Cmd::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location", "-o"])
        .arg(&source)
        .arg(format!(
            "https://codeload.github.com/macg4dave/ShellMate/tar.gz/{commit}"
        ))
        .run()?;
    Cmd::new("tar")
        .arg("-xzf")
        .arg(&source)
        .arg("-C")
        .arg(upstream.path())
        .arg("--strip-components=1")
        .run()?;
    Cmd::new("chown")
        .args(["-R", "alice:"])
        .arg(upstream.path())
        .run()?;
    run_as(
        "alice",
        &[
            "SHELLMATE_ROOT=/usr/share/shellmate",
            "SHELLMATE_PROFILE=/usr/share/shellmate/shellmate.bash",
        ],
    )?
    .args(["make", "-C"])
    .arg(upstream.path())
    .arg("test")
    .stream()?;

    let broken = Path::new(ROOT).join("profile.d/zz-broken.sh");
    write(&broken, "if then\nexit 3\nset -e\nfalse\n")?;
    launch("alice", &[], &["-i", "-c", "echo alive"], "alive", false)?;
    fs::remove_file(&broken).at(&broken)?;
    let hidden = Path::new(ROOT).join("shellmate.bash.test-hidden");
    fs::rename(PROFILE, &hidden).at(&hidden)?;
    let missing = session("alice", &[], &[], "none");
    fs::rename(&hidden, PROFILE).at(&hidden)?;
    missing?;

    apt()
        .args(["install", "-y", "-qq", "--reinstall", "bash"])
        .stream()?;
    assert(
        intact_diversion()?,
        "Reinstalling Bash changed its diversion or files",
    )?;
    for entry in fs::read_dir("/etc").at(Path::new("/etc"))? {
        let name = entry.at(Path::new("/etc"))?.file_name();
        assert(
            !name.to_string_lossy().starts_with("bash.bashrc.dpkg-"),
            "Bash reinstall left a conffile behind",
        )?;
    }
    session("alice", &[], &[], ROOT)?;

    append(Path::new(DEFAULT), "BASH_PROFILE_MOTD=0  # local change\n")?;
    let temporary = TempDir::new("tillyos-shellmate-upgrade-")?;
    let repack = temporary.path().join("source");
    let next_packages = temporary.path().join("packages");
    fs::create_dir(&next_packages).at(&next_packages)?;
    Cmd::new("dpkg-deb")
        .arg("-R")
        .arg(&deb)
        .arg(&repack)
        .run()?;
    let next = format!("{package_version}+test1");
    changed_version(&repack.join("DEBIAN/control"), &next)?;
    Cmd::new("dpkg-deb")
        .args(["-b", "-Zxz"])
        .arg(&repack)
        .arg(next_packages.join(format!("shellmate_{next}_all.deb")))
        .run()?;
    let next_archive = Path::new("/srv/archive-next");
    key.build(&next_packages, next_archive, "")?;
    select_archive(next_archive)?;
    apt_update()?;
    apt().args(["upgrade", "-y", "-qq"]).stream()?;
    assert(
        version("shellmate")? == next
            && read_text(Path::new(DEFAULT))?.contains("BASH_PROFILE_MOTD=0  # local change")
            && intact_diversion()?
            && diversion()?
                .lines()
                .filter(|line| line.contains("shellmate"))
                .count()
                == 1,
        "Upgrading ShellMate lost the new version, local setting or diversion",
    )?;
    session("alice", &[], &[], ROOT)?;

    apt().args(["remove", "-y", "-qq", "shellmate"]).stream()?;
    assert(
        Path::new(BASHRC).is_file()
            && !Path::new(BASHRC).is_symlink()
            && sha256_file(Path::new(BASHRC))? == original
            && !path_occupied(Path::new(DIST))?
            && !diversion()?.contains("shellmate"),
        "Removing ShellMate did not restore Debian's Bash startup",
    )?;
    for user in ["alice", "bob", "root"] {
        launch(
            user,
            &[],
            &[
                "-i",
                "-c",
                "declare -F sysinfo >/dev/null && echo loaded; echo alive",
            ],
            "alive",
            true,
        )?;
    }
    assert(
        Path::new(DEFAULT).is_file(),
        "Removing ShellMate discarded the conffile before purge",
    )?;
    apt().args(["purge", "-y", "-qq", "shellmate"]).stream()?;
    assert(
        !Path::new(DEFAULT).exists() && !Path::new(ROOT).exists() && before == fingerprints()?,
        "Purge left packaged files or modified personal or skeleton files",
    )?;
    apt().args(["install", "-y", "-qq", "shellmate"]).stream()?;
    session("alice", &[], &[], ROOT)
}
