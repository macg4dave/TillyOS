use std::fs;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, read_text, write};
use tillyos::process::Cmd;

mod apps;
mod branding;
mod kernel_apt;
mod shellmate;

pub(crate) fn dispatch(args: &[&str]) -> Result<String> {
    ensure(
        Path::new("/.dockerenv").is_file()
            || std::env::var_os("TILLYOS_DISPOSABLE").is_some_and(|value| !value.is_empty()),
        || "Package regression tests require a disposable container".into(),
    )?;
    match args {
        ["branding-x11"] => branding::x11()?,
        ["kernel-apt"] => kernel_apt::run()?,
        [suite @ ("apps" | "branding" | "shellmate"), packages] => {
            let packages = fs::canonicalize(packages).at(Path::new(packages))?;
            match *suite {
                "apps" => apps::run(&packages)?,
                "branding" => branding::run(&packages)?,
                _ => shellmate::run(&packages)?,
            }
        }
        _ => {
            return Err(Error::invalid(
                "Usage: tillyos package test kernel-apt | <apps | branding | shellmate> PACKAGES",
            ));
        }
    }
    Ok(format!("{} package checks passed", args[0]))
}

fn assert(condition: bool, failure: impl Into<String>) -> Result<()> {
    ensure(condition, || failure.into())
}

fn arch() -> Result<String> {
    Ok(Cmd::new("dpkg")
        .arg("--print-architecture")
        .text()?
        .trim()
        .into())
}

fn package(packages: &Path, name: &str, architecture: &str) -> Result<PathBuf> {
    let files = fs::read_dir(packages)
        .at(packages)?
        .map(|entry| entry.map(|entry| entry.path()).at(packages))
        .collect::<Result<Vec<_>>>()?;
    let matching: Vec<_> = files
        .into_iter()
        .filter(|file| {
            file.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|file| {
                    file.starts_with(&format!("{name}_"))
                        && file.ends_with(&format!("_{architecture}.deb"))
                })
        })
        .collect();
    match matching.as_slice() {
        [file] if file.is_file() => Ok(file.clone()),
        _ => Err(Error::invalid(format!(
            "Expected one {name} package for {architecture} in {}",
            packages.display()
        ))),
    }
}

fn apt() -> Cmd {
    Cmd::new("apt-get")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .env("LC_ALL", "C")
}

fn apt_update() -> Result<()> {
    let output = apt().arg("update").capture()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert(
        output.status.success()
            && stderr.lines().chain(stdout.lines()).all(|line| {
                !["W:", "E:", "Err:"]
                    .iter()
                    .any(|prefix| line.starts_with(prefix))
            }),
        format!("APT update reported problems\n{stdout}{stderr}"),
    )
}

fn installed(name: &str) -> bool {
    Cmd::new("dpkg-query")
        .args(["-W", "-f=${db:Status-Abbrev}", name])
        .text()
        .is_ok_and(|status| status == "ii ")
}

fn version(name: &str) -> Result<String> {
    Cmd::new("dpkg-query")
        .args(["-W", "-f=${Version}", name])
        .text()
}

fn package_plan(plan: &str, action: &str, package: &str) -> bool {
    plan.lines().any(|line| {
        let mut words = line.split_whitespace();
        words.next() == Some(action)
            && words
                .next()
                .is_some_and(|name| name.split(':').next() == Some(package))
    })
}

fn changed_version(path: &Path, version: &str) -> Result<()> {
    let source = read_text(path)?;
    let mut found = false;
    let mut text = String::new();
    for line in source.lines() {
        if line.starts_with("Version: ") {
            text.push_str(&format!("Version: {version}\n"));
            found = true;
        } else {
            text.push_str(line);
            text.push('\n');
        }
    }
    assert(found, format!("Missing version in {}", path.display()))?;
    write(path, text)
}

struct ArchiveKey {
    home: TempDir,
    fingerprint: String,
}

impl ArchiveKey {
    fn new(name: &str) -> Result<Self> {
        let home = TempDir::new("tillyos-test-gnupg-")?;
        let gpg = || {
            Cmd::new("gpg")
                .arg("--homedir")
                .arg(home.path())
                .arg("--batch")
        };
        gpg()
            .args([
                "--quiet",
                "--passphrase",
                "",
                "--quick-gen-key",
                name,
                "ed25519",
                "sign",
                "never",
            ])
            .run()?;
        let keys = gpg().args(["--with-colons", "--list-secret-keys"]).text()?;
        let fingerprint = keys
            .lines()
            .find(|line| line.starts_with("fpr:"))
            .and_then(|line| line.split(':').nth(9))
            .ok_or_else(|| Error::invalid("Missing test signing key fingerprint"))?
            .into();
        Ok(Self { home, fingerprint })
    }

    fn build(&self, packages: &Path, output: &Path, published: &str) -> Result<()> {
        crate::package::archive(
            packages,
            output,
            &self.fingerprint,
            published,
            Some(self.home.path()),
        )
        .map(drop)
    }
}

fn archive_tools() -> Result<()> {
    apt().args(["update", "-qq"]).stream()?;
    apt()
        .args([
            "install",
            "-y",
            "-qq",
            "--no-install-recommends",
            "apt-utils",
            "gpg",
            "gpg-agent",
            "curl",
            "ca-certificates",
            "xz-utils",
        ])
        .stream()
}

const TEST_KEY: &str = "/usr/share/keyrings/tillyos-test.asc";

fn select_archive(path: &Path) -> Result<()> {
    write(
        Path::new("/etc/apt/sources.list.d/tillyos.sources"),
        format!(
            "Types: deb\nURIs: file:{}\nSuites: trixie\nComponents: main\nSigned-By: {TEST_KEY}\n",
            path.display()
        ),
    )
}

fn configure_archive(path: &Path) -> Result<()> {
    Cmd::new("install")
        .args(["-m", "0644"])
        .arg(path.join("tillyos-archive-keyring.asc"))
        .arg(TEST_KEY)
        .run()?;
    select_archive(path)?;
    apt_update()
}
