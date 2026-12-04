use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::{TempDir, read_text, walk};
use tillyos::process::Cmd;
use tillyos::repo::Repo;

fn compare(left: &str, operation: &str, right: &str) -> Result<bool> {
    let (code, stderr) = Cmd::new("dpkg")
        .args(["--compare-versions", left, operation, right])
        .probe()?;
    match code {
        0 => Ok(true),
        1 => Ok(false),
        _ => Err(Error::invalid(format!(
            "dpkg version comparison failed: {stderr}"
        ))),
    }
}

fn append(variable: &str, message: &str) -> Result<()> {
    if let Some(path) = std::env::var_os(variable) {
        let path = Path::new(&path);
        writeln!(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .at(path)?,
            "{message}"
        )
        .at(path)?;
    }
    Ok(())
}

pub(crate) fn check_release(root: &Path) -> Result<String> {
    let reviewed = Repo::new(root).kernel_lock()?.version;
    let release =
        tillyos::packages::changelog_version(&read_text(&root.join("debian/changelog"))?)?;
    let key = crate::docker::mount(
        &root.join("apps/keys/tillyos-archive-keyring.asc"),
        "/tillyos.asc:ro",
    )?;
    let bootstrap = r#"set -e
printf '%s\n' 'deb http://deb.debian.org/debian trixie-backports main' >/etc/apt/sources.list.d/backports.list
apt-get -o APT::Update::Error-Mode=any update -qq >&2
apt-get install -y -qq --no-install-recommends ca-certificates >&2
printf '%s\n' 'deb [signed-by=/tillyos.asc] https://macg4dave.github.io/TillyOS trixie main' >/etc/apt/sources.list.d/tillyos.list
apt-get -o APT::Update::Error-Mode=any update -qq >&2
exec apt-cache madison linux-image-arm64 tillyos-kernel-magneton"#;
    let versions = Cmd::new("docker")
        .args([
            "run",
            "--rm",
            "-v",
            &key,
            "debian:trixie-slim",
            "sh",
            "-c",
            bootstrap,
        ])
        .text()?;
    let find = |name, repository| {
        versions
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('|').map(str::trim);
                Some((fields.next()?, fields.next()?, fields.next()?))
            })
            .find(|(package, _, source)| *package == name && source.contains(repository))
            .map(|(_, version, _)| version)
    };
    let newest = find("linux-image-arm64", "trixie-backports")
        .ok_or_else(|| Error::invalid("Missing Debian backports kernel version"))?;
    let published = find("tillyos-kernel-magneton", "macg4dave.github.io");
    let summary = format!(
        "Reviewed kernel: {reviewed}\n\nDebian backports: {newest}\n\nPublished metapackage: {}",
        published.unwrap_or("none")
    );
    append("GITHUB_STEP_SUMMARY", &summary)?;
    if compare(newest, "gt", &reviewed)? {
        println!(
            "::notice::Debian backports kernel {newest} requires an updated lock and hardware fixes on main."
        );
    }
    if published
        .map(|version| compare(&release, "gt", version))
        .transpose()?
        .unwrap_or(true)
    {
        append("GITHUB_OUTPUT", "build=true")?;
    }
    Ok(summary)
}

pub(crate) fn check_dkms(bundle: &Path, abi: &str) -> Result<String> {
    ensure(crate::magneton::safe_token(abi, b".+-"), || {
        "Invalid kernel ABI".into()
    })?;
    ensure(
        Cmd::new("dpkg").arg("--print-architecture").text()?.trim() == "arm64",
        || "DKMS verification requires ARM64".into(),
    )?;
    let mut required = Vec::new();
    let mut meta = Vec::new();
    for file in walk(bundle)? {
        let Some(name) = file.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.ends_with(".deb") || file.components().count() != 1 {
            continue;
        }
        let path = bundle.join(file.clone());
        if ["linux-base-", "linux-headers-", "linux-kbuild-"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            required.push(path);
        } else if name.starts_with("tillyos-kernel-magneton_") {
            meta.push(path);
        }
    }
    let [meta] = meta.as_slice() else {
        return Err(Error::invalid("Expected one Magneton kernel metapackage"));
    };
    ensure(required.len() >= 3, || {
        "The kernel bundle lacks DKMS build prerequisites".into()
    })?;
    let apt = || Cmd::new("apt-get").env("DEBIAN_FRONTEND", "noninteractive");
    apt()
        .args(["-o", "APT::Update::Error-Mode=any", "update", "-qq"])
        .stream()?;
    apt()
        .args([
            "install",
            "-y",
            "-qq",
            "--no-install-recommends",
            "dkms",
            "gcc",
            "openssl",
        ])
        .args(&required)
        .stream()?;
    let tree = TempDir::new("tillyos-dkms-")?;
    Cmd::new("dpkg-deb")
        .arg("-x")
        .arg(meta)
        .arg(tree.path())
        .run()?;
    let directory = tree.path().join("usr/share/tillyos/dkms");
    let mut count = 0;
    for file in walk(&directory)?
        .into_iter()
        .filter(|path| path.file_name().is_some_and(|name| name == "dkms.conf"))
    {
        let file = directory.join(file);
        let config = read_text(&file)?;
        let value = |key| {
            config
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('"')?.strip_suffix('"'))
                .filter(|value| crate::magneton::safe_token(value, b".+_-"))
                .ok_or_else(|| {
                    Error::invalid(format!("Missing or invalid {key} in {}", file.display()))
                })
        };
        let module = value("PACKAGE_NAME=")?;
        let version = value("PACKAGE_VERSION=")?;
        let tree = file
            .parent()
            .ok_or_else(|| Error::invalid("Missing DKMS source directory"))?;
        Cmd::new("dkms").arg("add").arg(tree).stream()?;
        Cmd::new("dkms")
            .args([
                "build",
                "-m",
                module,
                "-v",
                version,
                "-k",
                abi,
                "--kernelsourcedir",
            ])
            .arg(format!("/usr/src/linux-headers-{abi}"))
            .stream()?;
        count += 1;
    }
    ensure(count > 0, || "No DKMS modules were built".into())?;
    Ok(format!("Built {count} DKMS modules for {abi}"))
}
