use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tillyos::error::{IoContext, Result};
use tillyos::fsutil::{TempDir, sha256_file, write};
use tillyos::process::Cmd;

use super::{arch, assert, package_plan};

const OLD: &str = "linux-image-7.3.4+deb13-arm64";
const NEW: &str = "linux-image-7.3.5+deb13-arm64";
const UNREVIEWED: &str = "linux-image-7.3.6+deb13-arm64";
const META: &str = "tillyos-kernel-magneton";
const GENERIC: &str = "linux-image-arm64";
const UPDATE: &str = "ordinary-update";

fn stanza(arch: &str, name: &str, version: u8, depends: &str, installed: bool) -> String {
    let mut text = format!(
        "Package: {name}\nVersion: {version}\nArchitecture: {arch}\nMaintainer: Test <test@example.invalid>\nDescription: APT fixture\n"
    );
    if !depends.is_empty() {
        text.push_str(&format!("Depends: {depends}\n"));
    }
    if installed {
        text.push_str("Status: install ok installed\n\n");
    } else {
        text.push_str(&format!("Filename: pool/{name}_{version}.deb\nSize: 1\n\n"));
    }
    text
}

pub(super) fn run() -> Result<()> {
    let directory = TempDir::new("tillyos-kernel-apt-")?;
    let root = directory.path();
    fs::set_permissions(root, fs::Permissions::from_mode(0o755)).at(root)?;
    let arch = arch()?;
    let path = format!("main/binary-{arch}/Packages");
    let debian = root.join("Debian/dists/trixie").join(&path);
    let tillyos = root.join("TillyOS/dists/trixie").join(&path);
    for origin in ["Debian", "TillyOS"] {
        let index = root
            .join(origin)
            .join("dists/trixie")
            .join(format!("main/binary-{arch}"));
        fs::create_dir_all(&index).at(&index)?;
    }
    let available =
        |name: &str, version, depends: &str| stanza(&arch, name, version, depends, false);
    let installed =
        |name: &str, version, depends: &str| stanza(&arch, name, version, depends, true);
    let baseline = installed(OLD, 1, "")
        + &installed(META, 1, &format!("{OLD} (= 1)"))
        + &installed(UPDATE, 1, "");
    write(&root.join("status"), &baseline)?;
    write(
        &debian,
        available(OLD, 2, "")
            + &available(NEW, 1, "")
            + &available(UNREVIEWED, 1, "")
            + &available(GENERIC, 3, UNREVIEWED)
            + &available(UPDATE, 2, ""),
    )?;
    let initial = available(OLD, 1, "") + &available(GENERIC, 4, UNREVIEWED);
    write(&tillyos, &initial)?;
    for directory in ["preferences.d", "lists"] {
        fs::create_dir(root.join(directory)).at(root)?;
    }
    let preferences = Path::new("kernel/00-tillyos-magneton-kernel.pref");
    fs::copy(
        preferences,
        root.join("preferences.d/00-tillyos-magneton-kernel.pref"),
    )
    .at(preferences)?;
    write(
        &root.join("sources.list"),
        format!(
            "deb [trusted=yes] file:{0}/Debian trixie main\ndeb [trusted=yes] file:{0}/TillyOS trixie main\n",
            root.display()
        ),
    )?;
    let apt = || {
        let mut command = super::apt().args([
            "-o",
            "Dir::Etc::sourceparts=-",
            "-o",
            "Dir::Etc::preferences=-",
        ]);
        for (field, file) in [
            ("Etc::sourcelist", "sources.list"),
            ("Etc::preferencesparts", "preferences.d"),
            ("State::lists", "lists"),
            ("State::status", "status"),
        ] {
            command = command
                .arg("-o")
                .arg(format!("Dir::{field}={}", root.join(file).display()));
        }
        command
    };
    let update = || {
        let date = Cmd::new("date").arg("-Ru").text()?;
        for origin in ["Debian", "TillyOS"] {
            let release = root.join(origin).join("dists/trixie");
            let index = release.join(&path);
            write(
                &release.join("Release"),
                format!(
                    "Origin: {origin}\nLabel: {origin}\nSuite: trixie\nCodename: trixie\nDate: {}\nArchitectures: {arch}\nComponents: main\nSHA256:\n {} {} {path}\n",
                    date.trim(),
                    sha256_file(&index)?,
                    fs::metadata(&index).at(&index)?.len()
                ),
            )?;
        }
        apt().args(["update", "-qq"]).stream()
    };
    let upgrade = || apt().args(["-s", "--with-new-pkgs", "upgrade"]).text();
    update()?;
    let plan = upgrade()?;
    assert(
        package_plan(&plan, "Inst", UPDATE)
            && !plan.lines().any(|line| line.starts_with("Inst linux-"))
            && !package_plan(&plan, "Inst", META),
        format!("Unexpected initial upgrade plan\n{plan}"),
    )?;
    for denied in [GENERIC, UNREVIEWED] {
        let (status, _) = apt().args(["-s", "install", denied]).probe()?;
        assert(status != 0, format!("{denied} escaped the kernel gate"))?;
    }
    write(
        &root.join("status"),
        baseline.clone() + &installed(GENERIC, 1, &format!("{OLD} (= 1)")),
    )?;
    let plan = apt().args(["-s", "remove", GENERIC]).text()?;
    assert(
        package_plan(&plan, "Remv", GENERIC)
            && !package_plan(&plan, "Remv", META)
            && !plan.lines().any(|line| {
                line.strip_prefix("Remv linux-image-")
                    .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
            }),
        format!("Removing the tracking package unexpectedly removed the reviewed kernel\n{plan}"),
    )?;
    write(&root.join("status"), baseline)?;
    write(
        &tillyos,
        initial + &available(NEW, 1, "") + &available(META, 2, &format!("{NEW} (= 1)")),
    )?;
    update()?;
    let plan = upgrade()?;
    assert(
        [NEW, META, UPDATE]
            .iter()
            .all(|package| package_plan(&plan, "Inst", package))
            && !plan.lines().any(|line| line.starts_with("Remv "))
            && [OLD, UNREVIEWED]
                .iter()
                .all(|package| !package_plan(&plan, "Inst", package)),
        format!("Unexpected reviewed upgrade plan\n{plan}"),
    )?;

    let candidate = format!("{META}=2");
    let plan = apt().args(["-s", "install", &candidate]).text()?;
    assert(
        [NEW, META]
            .iter()
            .all(|package| package_plan(&plan, "Inst", package))
            && [OLD, UNREVIEWED, UPDATE]
                .iter()
                .all(|package| !package_plan(&plan, "Inst", package))
            && !plan.lines().any(|line| line.starts_with("Remv ")),
        format!("Unexpected exact-version candidate install plan\n{plan}"),
    )
}
