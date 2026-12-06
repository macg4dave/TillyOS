use std::fs;
use std::path::Path;

use tillyos::error::{IoContext, Result};
use tillyos::fsutil::{TempDir, copy_tree, read_text, sha256_file, write};
use tillyos::process::Cmd;

use super::{
    ArchiveKey, apt, apt_update, arch, archive_tools, assert, changed_version, configure_archive,
    installed, package, package_plan, select_archive, version,
};

const COLLECTIONS: &[&str] = &["internet", "media", "office", "tools", "dev"];
const VENDOR_APPS: &[&str] = &["google-chrome-stable", "code"];
const TOOLS: &str = "tillyos-apps-tools";
const COMMON: &str = "tillyos-apps-common";
const EXTRA: &str = "tillyos-apps-extra";

fn recommends(packages: &Path, name: &str) -> Result<Vec<String>> {
    Ok(
        crate::package::field(&package(packages, name, "all")?, "Recommends")?
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

fn state(app: &str, expected: &str) -> Result<()> {
    let output = Cmd::new("tillyos-apps").arg("status").text()?;
    let states: Vec<_> = output
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let state = words.next()?;
            (words.next()? == app).then_some(state)
        })
        .collect();
    assert(
        states == [expected],
        format!("{app} status: expected {expected}, got {states:?}"),
    )
}

pub(super) fn run(packages: &Path) -> Result<()> {
    let arch = arch()?;
    assert(
        arch == "arm64",
        format!("Application collection verification requires ARM64, got {arch}"),
    )?;
    archive_tools()?;
    let key = ArchiveKey::new("TillyOS test archive")?;
    let archive = Path::new("/srv/archive");
    key.build(packages, archive, "")?;
    configure_archive(archive)?;
    let policy = || {
        Cmd::new("apt-cache")
            .args(["policy", "tillyos-apps"])
            .text()
    };
    assert(
        policy()?.contains("file:/srv/archive trixie/main"),
        "The signed archive is not used",
    )?;

    let forged = Path::new("/srv/forged");
    copy_tree(archive, forged)?;
    let wrong = ArchiveKey::new("Forged TillyOS archive")?;
    Cmd::new("gpg")
        .arg("--homedir")
        .arg(wrong.home.path())
        .args(["--batch", "--yes", "--clearsign", "-o"])
        .arg(forged.join("dists/trixie/InRelease"))
        .arg(forged.join("dists/trixie/Release"))
        .run()?;
    select_archive(forged)?;
    let rejected = apt().arg("update").capture()?;
    let diagnostics = String::from_utf8_lossy(&rejected.stderr);
    assert(
        diagnostics.lines().any(|line| {
            (line.starts_with("W:") || line.starts_with("E:")) && line.contains("/srv/forged")
        }) && !policy()?.contains("file:/srv/forged"),
        format!("APT did not reject the forged archive\n{diagnostics}"),
    )?;
    select_archive(archive)?;
    apt_update()?;

    let plan = apt().args(["install", "-s", "tillyos-apps-full"]).text()?;
    assert(
        package_plan(&plan, "Inst", "tillyos-apps") && !package_plan(&plan, "Inst", EXTRA),
        format!("Unexpected application set in full installation\n{plan}"),
    )?;
    for group in COLLECTIONS {
        let collection = format!("tillyos-apps-{group}");
        assert(
            package_plan(&plan, "Inst", &collection),
            format!("Full installation lacks {collection}"),
        )?;
        for app in recommends(packages, &collection)? {
            assert(
                package_plan(&plan, "Inst", &app) || installed(&app),
                format!("{app} is unavailable on {arch}"),
            )?;
        }
    }

    apt().args(["install", "-y", "-qq", TOOLS]).stream()?;
    for app in recommends(packages, TOOLS)? {
        assert(
            installed(&app),
            format!("{app} was not installed with {TOOLS}"),
        )?;
    }
    state("jq", "installed")?;
    apt().args(["remove", "-y", "-qq", "htop"]).stream()?;
    assert(installed(TOOLS), "Removing htop removed the collection")?;
    state("htop", "available")?;

    let work = TempDir::new("tillyos-app-upgrade-")?;
    let update = work.path().join("packages");
    fs::create_dir(&update).at(&update)?;
    let common = package(packages, COMMON, &arch)?;
    fs::copy(&common, update.join(common.file_name().unwrap_or_default())).at(&common)?;
    let unpacked = work.path().join("tools");
    let tools = package(packages, TOOLS, "all")?;
    Cmd::new("dpkg-deb")
        .arg("-R")
        .arg(&tools)
        .arg(&unpacked)
        .run()?;
    let control = unpacked.join("DEBIAN/control");
    let text = read_text(&control)?;
    assert(
        text.contains("Recommends: "),
        "Fixture tools package has no recommendations",
    )?;
    write(
        &control,
        text.replacen("Recommends: ", "Recommends: hello, ", 1),
    )?;
    let candidate = update.join("tillyos-apps-tools_candidate_all.deb");
    let build = || {
        Cmd::new("dpkg-deb")
            .arg("-b")
            .arg(&unpacked)
            .arg(&candidate)
            .run()
    };
    build()?;
    let live_url = format!("file://{}", archive.display());
    assert(
        crate::package::archive_current(&update, &live_url)?,
        "The rebuilt collection should skip publication at its current version",
    )?;
    let refused = key.build(&update, Path::new("/srv/rejected"), &live_url);
    assert(
        refused.is_err_and(|error| {
            error
                .to_string()
                .contains("differs from the published package")
        }),
        "Changed package contents at the published version were accepted",
    )?;
    let previous = crate::package::field(&tools, "Version")?;
    let next = format!("{previous}+test1");
    changed_version(&control, &next)?;
    build()?;
    assert(
        !crate::package::archive_current(&update, &live_url)?,
        "A new collection version was skipped",
    )?;
    let next_archive = Path::new("/srv/archive2");
    key.build(&update, next_archive, &live_url)?;
    let old_pool = archive.join("pool/main");
    for entry in fs::read_dir(&old_pool).at(&old_pool)? {
        let file = entry.at(&old_pool)?;
        let name = file.file_name();
        if !name.to_string_lossy().starts_with("tillyos-apps-tools_") {
            assert(
                sha256_file(&file.path())?
                    == sha256_file(&next_archive.join("pool/main").join(&name))?,
                format!(
                    "Publishing only the upgrade changed {}",
                    name.to_string_lossy()
                ),
            )?;
        }
    }
    select_archive(next_archive)?;
    apt_update()?;
    apt()
        .args(["upgrade", "-y", "-qq", "--with-new-pkgs"])
        .stream()?;
    assert(
        version(TOOLS)? == next && installed("hello") && !installed("htop"),
        "Upgrade did not preserve the removed application or install the new recommendation",
    )?;
    apt().args(["remove", "-y", "-qq", TOOLS]).stream()?;
    assert(
        installed("jq") && package_plan(&apt().args(["autoremove", "-s"]).text()?, "Remv", "jq"),
        "Removing the collection should leave jq available for autoremove",
    )?;
    apt()
        .args(["install", "-y", "-qq", TOOLS, EXTRA])
        .stream()?;

    for app in VENDOR_APPS {
        assert(
            !installed(app),
            format!("{app} was installed without the vendor repository"),
        )?;
        state(app, "needs-repo")?;
    }
    apt()
        .args([
            "install",
            "-y",
            "-qq",
            "--no-install-recommends",
            "tillyos-repo-google-chrome",
            "tillyos-apps-dev",
        ])
        .stream()?;
    let sources = Path::new("/etc/apt/sources.list.d");
    for name in ["google-chrome.sources", "tillyos-vscode.sources"] {
        let config = read_text(&sources.join(name))?;
        assert(
            config.starts_with("# Added by tillyos-repo-")
                && config
                    .lines()
                    .any(|line| line == format!("Architectures: {arch}")),
            format!("{name} has the wrong ownership or architecture"),
        )?;
    }
    state("code", "unknown")?;
    apt_update()?;
    for app in VENDOR_APPS {
        state(app, "available")?;
    }

    apt()
        .args(["install", "-y", "-qq"])
        .args(VENDOR_APPS)
        .stream()?;
    assert(
        !read_text(&sources.join("google-chrome.sources"))?.starts_with("# Added by tillyos-repo-")
            && !sources.join("vscode.sources").exists(),
        "Vendor packages did not adopt the intended repository configuration",
    )?;
    apt_update()?;
    let mut chrome_count = 0;
    for file in fs::read_dir(sources).at(sources)? {
        let file = file.at(sources)?.path();
        if file.is_file() && read_text(&file)?.contains("dl.google.com") {
            chrome_count += 1;
        }
    }
    assert(chrome_count == 1, "Duplicate Chrome sources")?;
    apt().args(["remove", "-y", "-qq", "code"]).stream()?;
    apt_update()?;
    state("code", "available")?;
    apt()
        .args([
            "purge",
            "-y",
            "-qq",
            "tillyos-apps-dev",
            "tillyos-repo-vscode",
            "tillyos-repo-google-chrome",
        ])
        .stream()?;
    assert(
        !sources.join("tillyos-vscode.sources").exists()
            && !Path::new("/usr/share/keyrings/tillyos-vscode.gpg").exists()
            && sources.join("google-chrome.sources").is_file(),
        "Removing opt-in repositories did not preserve only Chrome's own files",
    )?;
    apt_update()?;
    apt()
        .args(["purge", "-y", "-qq", "google-chrome-stable"])
        .stream()?;
    assert(
        !sources.join("google-chrome.sources").exists(),
        "Chrome's repository remains after purge",
    )?;
    apt_update()?;

    let flatpak = || Cmd::new("tillyos-apps").args(["flatpak", "--dry-run"]);
    let dry = flatpak().text()?;
    assert(
        dry.lines()
            .any(|line| line == "would install: io.missioncenter.MissionCenter")
            && dry
                .lines()
                .any(|line| line.starts_with("unsupported: com.discordapp.Discord ")),
        format!("Unexpected Flathub dry run\n{dry}"),
    )?;
    assert(
        !Cmd::new("flatpak")
            .args(["remotes", "--system", "--columns=name"])
            .text()?
            .lines()
            .any(|line| line == "flathub"),
        "Dry run added Flathub to the system",
    )?;
    let offline = flatpak()
        .env("https_proxy", "http://127.0.0.1:9")
        .capture()?;
    assert(
        !offline.status.success() && String::from_utf8_lossy(&offline.stderr).contains("could not"),
        "An unreachable Flathub was not reported separately",
    )?;
    apt()
        .args(["purge", "-y", "-qq", EXTRA, TOOLS, COMMON])
        .stream()?;
    assert(
        !Path::new("/usr/share/tillyos-apps").exists()
            && Cmd::new("dpkg").arg("--audit").output()?.is_empty(),
        "Package files or dpkg audit problems remain after purge",
    )
}
