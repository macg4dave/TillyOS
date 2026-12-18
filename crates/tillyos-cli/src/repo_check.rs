use std::fs;
use std::path::Path;

use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Options, Parser, Tag};
use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil::{path_occupied, walk};
use tillyos::policy::DVD_PACKAGES;
use tillyos::process::Cmd;
use tillyos::repo::Repo;

const REQUIRED: &[&str] = &[
    "readme.md",
    "ROADMAP.md",
    "HARDWARE.md",
    "TESTING.md",
    "CHANGELOG.md",
    "CONTRIBUTING.md",
    "LICENSE.md",
    "docs/DEBIAN-INSTALLER.md",
    "docs/DEVELOPMENT.md",
    "docs/RELEASING.md",
    "images/README.md",
    "images/STYLE-GUIDE.md",
    "images/screenshots/README.md",
    "systems/chromebook_corsola/installer.lock.json",
    "systems/chromebook_corsola/installer/firmware.lock.json",
    "systems/chromebook_corsola/installer/cursor.lock.json",
    "systems/chromebook_corsola/installer/dvd-packages.lock.json",
    "systems/chromebook_corsola/installer/overlay/preseed.cfg",
];

pub(crate) fn run(root: &Path) -> Result<String> {
    let root = fs::canonicalize(root).at(root)?;
    let mut failures = Vec::new();
    for (script, command) in [
        ("tools/test-image.sh", "tillyos dev test-image"),
        ("tools/release.sh", "tillyos release"),
        ("tests/test-image-test.sh", "cargo test -p tillyos-cli"),
        ("kernel/Test-MagnetonCandidate.ps1", "tillyos magneton test"),
        ("kernel/Set-MagnetonVerdict.ps1", "tillyos magneton verdict"),
        (
            "kernel/magneton-audio-check.py",
            "tillyos magneton audio-check",
        ),
        ("kernel/magneton-device-test.sh", "tillyos magneton test"),
        ("tools/package-build.sh", "tillyos package build"),
        ("apps/build-archive.sh", "tillyos package archive"),
        ("apps/tillyos-apps", "the tillyos-apps Rust binary"),
        ("apps/centre", "tillyos-software (crates/tillyos-software)"),
        ("apps/generate.py", "tillyos apps generate"),
        ("apps/test_centre.py", "cargo test -p tillyos-software"),
        ("apps/catalogue.tsv", "apps/catalogue.toml"),
        ("shellmate/build-package.sh", "tillyos package shellmate"),
        ("kernel/stage-release.sh", "tillyos package kernel-stage"),
        (
            "kernel/check-release.sh",
            "tillyos package kernel-check-release",
        ),
        ("kernel/check-dkms.sh", "tillyos package kernel-check-dkms"),
        ("tests/apps-package-test.sh", "tillyos package test apps"),
        (
            "tests/branding-package-test.sh",
            "tillyos package test branding",
        ),
        (
            "tests/shellmate-package-test.sh",
            "tillyos package test shellmate",
        ),
        (
            "tests/magneton-kernel-apt-test.sh",
            "tillyos package test kernel-apt",
        ),
    ] {
        if path_occupied(&root.join(script))? {
            failures.push(format!("Retired script {script}. Use {command}."));
        }
    }
    for name in REQUIRED {
        let path = root.join(name);
        if !fs::metadata(&path).is_ok_and(|item| item.is_file() && item.len() > 0) {
            failures.push(format!("Missing or empty required file: {name}"));
        }
    }
    let repo = Repo::new(&root);
    match repo.dvd_packages_lock() {
        Ok(lock) => {
            for name in DVD_PACKAGES {
                if !lock.packages.iter().any(|entry| entry.package == name) {
                    failures.push(format!("Offline DVD package lock is missing {name}"));
                }
            }
            let policy = repo.overlay().join("usr/share/tillyos/mesa-backports.pref");
            let mesa = fs::read_to_string(&policy).at(&policy)?;
            let mut pinned = mesa
                .lines()
                .filter_map(|line| line.strip_prefix("Package:"))
                .flat_map(str::split_ascii_whitespace)
                .peekable();
            if pinned.peek().is_none() {
                failures.push("Mesa backports preference names no packages".into());
            }
            for name in pinned {
                if !lock
                    .packages
                    .iter()
                    .any(|entry| entry.package == name && entry.version.contains("~bpo13+"))
                {
                    failures.push(format!(
                        "Offline DVD package lock is missing backports {name}"
                    ));
                }
            }
        }
        Err(error) => failures.push(error.to_string()),
    }
    let mut files = fs::read_dir(&root)
        .at(&root)?
        .map(|entry| entry.map(|entry| entry.path()).at(&root))
        .collect::<Result<Vec<_>>>()?;
    let roots = ["docs", "images", "themes", "systems", "tools", "tests"];
    for tree in roots {
        let tree = root.join(tree);
        if tree.is_dir() {
            files.extend(walk(&tree)?.into_iter().map(|path| tree.join(path)));
        }
    }
    files.sort();
    let mut docs = 0;
    let mut svgs = 0;
    let mut scripts = 0;
    for file in files.into_iter().filter(|file| file.is_file()) {
        let relative = file
            .strip_prefix(&root)
            .map_err(|_| Error::invalid("Check path escaped checkout"))?;
        match file.extension().and_then(|extension| extension.to_str()) {
            Some("md") => {
                check_links(
                    &root,
                    &file,
                    &fs::read_to_string(&file).at(&file)?,
                    &mut failures,
                );
                docs += 1;
            }
            Some("svg") if relative.starts_with("images") || relative.starts_with("themes") => {
                if let Err(error) = check_svg(&fs::read_to_string(&file).at(&file)?) {
                    failures.push(format!("{}: {error}", relative.display()));
                }
                svgs += 1;
            }
            Some("sh")
                if ["systems", "tools", "tests"]
                    .iter()
                    .any(|tree| relative.starts_with(tree)) =>
            {
                if let Err(error) = Cmd::new("bash")
                    .args(["-n", "-s"])
                    .stdin(fs::read(&file).at(&file)?)
                    .run()
                {
                    failures.push(format!("{}: {error}", relative.display()));
                }
                scripts += 1;
            }
            _ => {}
        }
    }
    if failures.is_empty() {
        Ok(format!(
            "Checked the offline DVD package lock, {docs} Markdown files, {svgs} SVGs and {scripts} shell scripts."
        ))
    } else {
        Err(Error::invalid(failures.join("\n")))
    }
}

fn check_links(root: &Path, file: &Path, text: &str, failures: &mut Vec<String>) {
    for (event, offset) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
        if let Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) = event {
            let path = dest_url.split(['#', '?']).next().unwrap_or_default();
            if path.is_empty() || path.starts_with("//") || has_scheme(path) {
                continue;
            }
            let target = percent_decode_str(path)
                .decode_utf8()
                .ok()
                .and_then(|path| {
                    let target = if let Some(path) = path.strip_prefix('/') {
                        root.join(path)
                    } else {
                        file.parent()?.join(path.as_ref())
                    };
                    fs::canonicalize(target).ok()
                });
            if target.is_none_or(|path| !path.starts_with(root)) {
                let line = text[..offset.start]
                    .bytes()
                    .filter(|byte| *byte == b'\n')
                    .count()
                    + 1;
                let relative = file.strip_prefix(root).unwrap_or(file);
                failures.push(format!(
                    "{}:{line}: broken local link {dest_url}",
                    relative.display()
                ));
            }
        }
    }
}

fn has_scheme(path: &str) -> bool {
    path.split_once(':').is_some_and(|(scheme, _)| {
        scheme
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte))
    })
}

fn check_svg(text: &str) -> Result<()> {
    let document =
        roxmltree::Document::parse(text).map_err(|error| Error::invalid(error.to_string()))?;
    let tag = document.root_element().tag_name();
    if tag.name() == "svg" && tag.namespace() == Some("http://www.w3.org/2000/svg") {
        Ok(())
    } else {
        Err(Error::invalid("Expected an SVG root element"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tillyos::fsutil::TempDir;

    // dh_installdeb expands the marker even inside shell comments. Any
    // trailing prose then becomes a command after the generated snippet.
    #[test]
    fn debhelper_marker_appears_once_on_its_own_line() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for dir in ["debian", "apps/debian", "shellmate/debian"] {
            let dir = root.join(dir);
            for entry in fs::read_dir(&dir).at(&dir)? {
                let path = entry.at(&dir)?.path();
                if !matches!(
                    path.extension().and_then(|ext| ext.to_str()),
                    Some("preinst" | "postinst" | "prerm" | "postrm")
                ) {
                    continue;
                }
                let script = fs::read_to_string(&path).at(&path)?;
                let markers: Vec<_> = script
                    .lines()
                    .filter(|line| line.contains("#DEBHELPER#"))
                    .collect();
                assert_eq!(markers, ["#DEBHELPER#"], "{}", path.display());
            }
        }
        Ok(())
    }

    #[test]
    fn checks_reference_links_and_images_but_skips_code_and_remote_urls() -> Result<()> {
        let work = TempDir::new("repo-check-")?;
        let root = fs::canonicalize(work.path()).at(work.path())?;
        let present = root.join("some file.md");
        fs::write(&present, "").at(&present)?;
        let mut failures = Vec::new();
        check_links(
            &root,
            &root.join("readme.md"),
            "[exists][ref]\n![broken](/missing.png)\n`[code](missing)`\n[remote](https://example.org/missing)\n\n[ref]: some%20file.md#heading",
            &mut failures,
        );
        assert_eq!(failures, ["readme.md:2: broken local link /missing.png"]);
        Ok(())
    }

    #[test]
    fn svg_requires_well_formed_xml_and_the_svg_namespace() -> Result<()> {
        check_svg(r#"<svg xmlns="http://www.w3.org/2000/svg"><path/></svg>"#)?;
        assert!(check_svg("<svg/>").is_err());
        assert!(check_svg(r#"<svg xmlns="http://www.w3.org/2000/svg"><path></svg>"#).is_err());
        Ok(())
    }
}
