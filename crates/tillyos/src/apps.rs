//! The application catalogue (`apps/catalogue.toml`, installed as
//! `/usr/share/tillyos-apps/catalogue.toml`) and the vendor repository
//! descriptions next to it. TillyOS Software Centre, `tillyos-apps`, the
//! installer's software questions and the `tillyos-apps-*` packages all read
//! it, so what an application is and how it installs is written down once.
//! The file's own header describes each field.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::error::{Error, Result, ensure};
use crate::fsutil::read_text;

/// Where `tillyos-apps-common` installs the catalogue and repository files.
/// `TILLYOS_APPS_SHARE` overrides it, for tests and development.
pub fn share_dir() -> PathBuf {
    std::env::var_os("TILLYOS_APPS_SHARE")
        .filter(|value| !value.is_empty())
        .map_or_else(|| PathBuf::from("/usr/share/tillyos-apps"), PathBuf::from)
}

/// The catalogue's file name, in the repository's `apps/` and in [`share_dir`].
pub const CATALOGUE: &str = "catalogue.toml";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Catalogue {
    pub installer: InstallerText,
    #[serde(rename = "category")]
    pub categories: Vec<Category>,
    #[serde(rename = "app")]
    pub apps: Vec<App>,
    #[serde(rename = "release", default)]
    pub releases: Vec<Release>,
}

/// Wording the installer's questions take from the catalogue.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct InstallerText {
    /// What the Recommended profile adds, as one phrase.
    pub recommended_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Category {
    pub id: String,
    pub name: String,
}

/// One application as people know it. Its packages install and remove
/// together.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct App {
    pub id: String,
    pub category: String,
    pub name: String,
    /// One short sentence: what it is for.
    pub summary: String,
    /// The freedesktop icon name its desktop file uses.
    #[serde(default)]
    pub icon: Option<String>,
    pub packages: Vec<String>,
    /// Estimated download in bytes.
    pub download: u64,
    #[serde(default)]
    pub recommended: bool,
    /// Debian architectures it is offered on; empty for all.
    #[serde(default)]
    pub architectures: Vec<String>,
    /// The `tillyos-repo-NAME` vendor repository it needs.
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub includes: Vec<String>,
    #[serde(default)]
    pub desktop: Vec<DesktopVariant>,
    #[serde(default)]
    pub default_app: Vec<DefaultApp>,
    #[serde(default)]
    pub config_file: Vec<ConfigFile>,
    #[serde(default)]
    pub flatpak_remote: Option<FlatpakRemote>,
}

/// Different packages on a desktop that has `when` installed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct DesktopVariant {
    pub when: String,
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub instead: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct DefaultApp {
    pub package: String,
    pub desktop_file: String,
    pub types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ConfigFile {
    pub path: PathBuf,
    pub contents: String,
    #[serde(default)]
    pub unless_installed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct FlatpakRemote {
    pub name: String,
    pub url: String,
}

/// A package installed from an upstream release file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Release {
    pub package: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
    /// The file's size in bytes, for the download estimates.
    pub size: u64,
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
}

/// Packages the catalogue may never install or remove as an application:
/// TillyOS's own and Debian's desktop tasks.
pub fn is_protected(package: &str) -> bool {
    ["tillyos-", "task-"]
        .iter()
        .any(|prefix| package.starts_with(prefix))
}

impl App {
    /// The `tillyos-apps-*` package that recommends the app's packages.
    pub fn package_name(&self) -> String {
        format!("tillyos-apps-{}", self.id)
    }

    /// The installer's label: "name — summary". Debconf separates choices
    /// with commas, so the label has none.
    pub fn installer_label(&self) -> String {
        format!("{} — {}", self.name, self.summary.replace(',', ""))
    }

    /// Whether it is offered on Debian architecture `arch`.
    pub fn supports(&self, arch: &str) -> bool {
        self.architectures.is_empty() || self.architectures.iter().any(|item| item == arch)
    }

    /// The packages it installs on a system with `installed`: the first
    /// desktop variant whose `when` is installed applies.
    pub fn packages_for(&self, installed: &BTreeSet<String>) -> Vec<String> {
        let Some(variant) = self
            .desktop
            .iter()
            .find(|variant| installed.contains(&variant.when))
        else {
            return self.packages.clone();
        };
        if variant.instead.is_empty() {
            self.packages.iter().chain(&variant.add).cloned().collect()
        } else {
            variant.instead.clone()
        }
    }

    /// Whether everything it installs on this system is installed.
    pub fn is_installed(&self, installed: &BTreeSet<String>) -> bool {
        self.packages_for(installed)
            .iter()
            .all(|package| installed.contains(package))
    }

    /// Text that search matches: category, name, summary and package names.
    pub fn search_text(&self, category: &str) -> String {
        format!(
            "{category} {} {} {}",
            self.name,
            self.summary,
            self.packages.join(" ")
        )
        .to_lowercase()
    }
}

impl Catalogue {
    pub fn load(path: &Path) -> Result<Self> {
        Self::parse(&read_text(path)?)
            .map_err(|error| Error::invalid(format!("{}: {error}", path.display())))
    }

    /// Parse and check the catalogue (see [`Catalogue::validate`]).
    pub fn parse(text: &str) -> Result<Self> {
        let catalogue: Catalogue =
            toml::from_str(text).map_err(|error| Error::invalid(error.to_string()))?;
        catalogue.validate()?;
        Ok(catalogue)
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.id == id)
    }

    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|category| category.id == id)
    }

    /// The apps of one category, in catalogue order.
    pub fn apps_in<'a>(&'a self, category: &'a str) -> impl Iterator<Item = &'a App> {
        self.apps.iter().filter(move |app| app.category == category)
    }

    pub fn release(&self, package: &str) -> Option<&Release> {
        self.releases
            .iter()
            .find(|release| release.package == package)
    }

    /// The upstream release files an app installs.
    pub fn releases_for<'a>(&'a self, app: &'a App) -> impl Iterator<Item = &'a Release> {
        self.releases
            .iter()
            .filter(|release| app.packages.contains(&release.package))
    }

    /// The app's packages and those of the apps it includes.
    pub fn all_packages(&self, app: &App) -> BTreeSet<String> {
        let mut packages: BTreeSet<String> = app.packages.iter().cloned().collect();
        for included in app.includes.iter().filter_map(|id| self.app(id)) {
            packages.extend(included.packages.iter().cloned());
        }
        packages
    }

    /// Check what the programs that read the catalogue rely on: identifiers
    /// they put in package names, file names and debconf questions; each
    /// package in one app and none of TillyOS's own; references that
    /// resolve; pins that are pins.
    fn validate(&self) -> Result<()> {
        let mut categories = BTreeSet::new();
        for category in &self.categories {
            ensure(is_identifier(&category.id), || {
                format!("category {:?}: invalid id", category.id)
            })?;
            ensure(category.id == category.name.to_lowercase(), || {
                format!(
                    "category {:?}: id must be the name in lower case",
                    category.id
                )
            })?;
            ensure(categories.insert(category.id.as_str()), || {
                format!("category {:?} is repeated", category.id)
            })?;
        }
        let ids: BTreeSet<&str> = self.apps.iter().map(|app| app.id.as_str()).collect();
        ensure(ids.len() == self.apps.len(), || {
            "an app id is repeated".into()
        })?;
        let mut owners: BTreeMap<&str, &str> = BTreeMap::new();
        for app in &self.apps {
            let id = app.id.as_str();
            let fail = |message: &str| Error::invalid(format!("app {id:?}: {message}"));
            if !is_identifier(id) {
                return Err(fail("invalid id"));
            }
            if !categories.contains(app.category.as_str()) {
                return Err(fail("unknown category"));
            }
            if app.name.trim().is_empty() || app.summary.trim().is_empty() {
                return Err(fail("name and summary are required"));
            }
            if app.name.contains(',') {
                return Err(fail("the installer's choices cannot have a comma in name"));
            }
            if app.icon.as_deref().is_some_and(|icon| !is_icon_name(icon)) {
                return Err(fail("icon is an icon name, not a path"));
            }
            if !app.architectures.iter().all(|arch| is_identifier(arch)) {
                return Err(fail("invalid architecture"));
            }
            if app.packages.is_empty() || app.download == 0 {
                return Err(fail("packages and a download estimate are required"));
            }
            for package in &app.packages {
                if is_protected(package) {
                    return Err(fail(&format!("{package} is part of the system")));
                }
                if let Some(other) = owners.insert(package, id) {
                    return Err(fail(&format!("{package} is already in app {other:?}")));
                }
            }
            if app
                .repository
                .as_deref()
                .is_some_and(|name| !is_identifier(name))
            {
                return Err(fail("invalid repository name"));
            }
            for included in &app.includes {
                if included == id || !ids.contains(included.as_str()) {
                    return Err(fail(&format!("cannot include {included:?}")));
                }
            }
            for variant in &app.desktop {
                // `instead` becomes an alternative in the package's
                // Recommends, which needs one package on each side.
                let valid = match (variant.add.is_empty(), variant.instead.len()) {
                    (false, 0) => true,
                    (true, 1) => app.packages.len() == 1,
                    _ => false,
                };
                if !valid {
                    return Err(fail(
                        "a desktop variant has `add`, or one `instead` package for a one-package app",
                    ));
                }
                if variant
                    .add
                    .iter()
                    .chain(&variant.instead)
                    .any(|p| is_protected(p))
                {
                    return Err(fail("a desktop variant names a system package"));
                }
            }
            for default in &app.default_app {
                if !app.packages.contains(&default.package) || default.types.is_empty() {
                    return Err(fail(
                        "a default application must be one of the app's packages",
                    ));
                }
            }
            for file in &app.config_file {
                if !is_config_path(&file.path) {
                    return Err(fail("configuration files go under /etc"));
                }
            }
            if app
                .flatpak_remote
                .as_ref()
                .is_some_and(|remote| !is_identifier(&remote.name) || !is_https(&remote.url))
            {
                return Err(fail("invalid Flatpak remote"));
            }
        }
        for category in &self.categories {
            ensure(self.apps_in(&category.id).next().is_some(), || {
                format!("category {:?} has no apps", category.id)
            })?;
        }
        let mut released = BTreeSet::new();
        for release in &self.releases {
            let package = release.package.as_str();
            ensure(owners.contains_key(package), || {
                format!("release {package:?} is in no app")
            })?;
            ensure(released.insert(package), || {
                format!("release {package:?} is repeated")
            })?;
            ensure(
                is_https(&release.url)
                    && release.sha256.len() == 64
                    && release.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    && !release.version.is_empty()
                    && release.size > 0,
                || format!("release {package:?}: needs an https URL, SHA-256, version and size"),
            )?;
        }
        Ok(())
    }
}

/// Lower-case letters, digits and hyphens: safe in package names, paths
/// and debconf question names.
fn is_identifier(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// A freedesktop icon name, such as `org.gnome.Chess`: safe to join to an
/// icon directory.
fn is_icon_name(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('.')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.+".contains(&byte))
}

fn is_https(url: &str) -> bool {
    url.strip_prefix("https://")
        .is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace))
}

fn is_config_path(path: &Path) -> bool {
    path.starts_with("/etc")
        && path.components().count() > 2
        && path
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)))
}

/// A vendor repository's description, `repos/NAME.conf`, installed by its
/// `tillyos-repo-NAME` package: shell-style `key=value` lines.
#[derive(Debug, Clone)]
pub struct VendorRepo {
    pub name: String,
    config: BTreeMap<String, String>,
}

impl VendorRepo {
    pub fn open(share: &Path, name: &str) -> Result<Self> {
        ensure(
            !name.is_empty()
                && !name.starts_with('.')
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)),
            || format!("Invalid repository name: {name}"),
        )?;
        let path = share.join("repos").join(format!("{name}.conf"));
        let text = read_text(&path).map_err(|error| {
            Error::invalid(format!(
                "Unknown repository {name} (install tillyos-repo-{name}): {error}"
            ))
        })?;
        Ok(Self {
            name: name.to_owned(),
            config: parse_conf(&text),
        })
    }

    pub fn get(&self, field: &str) -> Result<&str> {
        self.config.get(field).map(String::as_str).ok_or_else(|| {
            Error::invalid(format!(
                "Missing {field} in the {} repository configuration",
                self.name
            ))
        })
    }

    pub fn supports(&self, arch: &str) -> Result<bool> {
        Ok(self
            .get("architectures")?
            .split_whitespace()
            .any(|item| item == arch))
    }
}

fn parse_conf(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let value = ['"', '\'']
                .iter()
                .find_map(|quote| value.strip_prefix(*quote)?.strip_suffix(*quote))
                .unwrap_or(value);
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::IoContext;

    const MINIMAL: &str = r#"
[installer]
recommended-summary = "Geany"

[[category]]
id = "internet"
name = "Internet"

[[app]]
id = "chat"
category = "internet"
name = "Dino"
summary = "Encrypted messaging over XMPP"
icon = "im.dino.Dino"
packages = ["dino-im"]
download = 1512520
recommended = true

[[app.desktop]]
when = "gnome-shell"
instead = ["chatty"]

[[app]]
id = "share"
category = "internet"
name = "LocalSend"
summary = "Share files with nearby devices"
packages = ["localsend", "rsync"]
download = 1
architectures = ["arm64"]
includes = ["chat"]

[[app.desktop]]
when = "plasma-desktop"
add = ["plasma-extra"]

[[release]]
package = "localsend"
version = "1.19.1"
url = "https://example.org/localsend.deb"
sha256 = "de0d03fa5d00d2769009cb9f5457e25bb5268b4ba721cb55327ba965184d6095"
size = 2
"#;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn shipped() -> Result<Catalogue> {
        Catalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/catalogue.toml"))
    }

    #[test]
    fn the_shipped_catalogue_is_valid() -> Result<()> {
        let catalogue = shipped()?;
        let recommended: BTreeSet<&str> = catalogue
            .apps
            .iter()
            .filter(|app| app.recommended)
            .map(|app| app.id.as_str())
            .collect();
        assert_eq!(
            recommended,
            BTreeSet::from([
                "chrome",
                "mailspring",
                "localsend",
                "editor",
                "drawing",
                "media",
                "vscode",
                "tools",
                "files",
                "monitor"
            ])
        );
        // The upstream releases are what Recommended relies on for mail and
        // file sharing; their files are arm64 builds.
        for package in ["localsend", "mailspring", "webmin"] {
            assert!(catalogue.release(package).is_some(), "{package}");
        }
        for id in ["localsend", "mailspring"] {
            let app = catalogue
                .app(id)
                .ok_or_else(|| Error::invalid(id.to_owned()))?;
            assert!(app.supports("arm64") && !app.supports("amd64"), "{id}");
        }
        // The offline installation's command-line apps are in the catalogue.
        for id in crate::policy::OFFLINE_COLLECTIONS {
            assert!(catalogue.app(id).is_some(), "{id}");
        }
        Ok(())
    }

    #[test]
    fn desktop_variants_add_or_replace() -> Result<()> {
        let catalogue = Catalogue::parse(MINIMAL)?;
        let chat = catalogue
            .app("chat")
            .ok_or_else(|| Error::invalid("chat"))?;
        let share = catalogue
            .app("share")
            .ok_or_else(|| Error::invalid("share"))?;
        assert_eq!(chat.packages_for(&set(&["gnome-shell"])), ["chatty"]);
        assert_eq!(chat.packages_for(&set(&["plasma-desktop"])), ["dino-im"]);
        assert_eq!(
            share.packages_for(&set(&["plasma-desktop"])),
            ["localsend", "rsync", "plasma-extra"]
        );
        assert!(chat.is_installed(&set(&["gnome-shell", "chatty"])));
        assert!(!chat.is_installed(&set(&["dino-im", "gnome-shell"])));
        assert_eq!(
            chat.installer_label(),
            "Dino — Encrypted messaging over XMPP"
        );
        assert_eq!(chat.package_name(), "tillyos-apps-chat");
        assert!(chat.supports("riscv64"));
        assert!(share.supports("arm64") && !share.supports("amd64"));
        assert_eq!(
            catalogue.all_packages(share),
            set(&["dino-im", "localsend", "rsync"])
        );
        let releases: Vec<&str> = catalogue
            .releases_for(share)
            .map(|release| release.package.as_str())
            .collect();
        assert_eq!(releases, ["localsend"]);
        Ok(())
    }

    #[test]
    fn invalid_catalogues_are_refused() {
        for (broken, why) in [
            (MINIMAL.replace("id = \"share\"", "id = \"chat\""), "repeated app"),
            (MINIMAL.replace("\"rsync\"", "\"dino-im\""), "package in two apps"),
            (MINIMAL.replace("\"rsync\"", "\"tillyos-settings\""), "system package"),
            (MINIMAL.replace("\"chatty\"", "\"task-gnome-desktop\""), "system variant"),
            (MINIMAL.replace("name = \"Internet\"", "name = \"Inter net\""), "category name"),
            (MINIMAL.replace("includes = [\"chat\"]", "includes = [\"nope\"]"), "include"),
            (MINIMAL.replace("name = \"Dino\"", "name = \"Dino, XMPP\""), "comma"),
            (MINIMAL.replace("im.dino.Dino", "../../etc/passwd"), "icon path"),
            (MINIMAL.replace("[\"arm64\"]", "[\"ARM 64\"]"), "architecture"),
            (MINIMAL.replace("https://example.org", "http://example.org"), "plain http"),
            (MINIMAL.replace("size = 2", "size = 0"), "release size"),
            (MINIMAL.replace("add = [\"plasma-extra\"]", "instead = [\"x\"]"), "instead"),
            (MINIMAL.replace("download = 1\n", "download = 1\ncolour = 1\n"), "unknown key"),
            (
                MINIMAL.replace(
                    "includes = [\"chat\"]",
                    "includes = [\"chat\"]\n\n[[app.config-file]]\npath = \"/etc/../root/x\"\ncontents = \"\"",
                ),
                "config path",
            ),
        ] {
            assert!(Catalogue::parse(&broken).is_err(), "{why}");
        }
    }

    #[test]
    fn system_packages_are_protected() {
        assert!(is_protected("tillyos-basesystem"));
        assert!(is_protected("task-xfce-desktop"));
        assert!(!is_protected("vlc"));
    }

    #[test]
    fn vendor_configuration_unquotes_values() -> Result<()> {
        let dir = crate::fsutil::TempDir::new("tillyos-apps-vendor-")?;
        let repos = dir.path().join("repos");
        std::fs::create_dir_all(&repos).at(&repos)?;
        crate::fsutil::write(
            &dir.path().join("repos/vscode.conf"),
            "# comment\ntitle=\"Visual Studio Code\"\nsources=tillyos-vscode.sources\narchitectures='amd64 arm64'\n",
        )?;
        let repo = VendorRepo::open(dir.path(), "vscode")?;
        assert_eq!(repo.get("title")?, "Visual Studio Code");
        assert_eq!(repo.get("sources")?, "tillyos-vscode.sources");
        assert!(repo.supports("arm64")?);
        assert!(!repo.supports("riscv64")?);
        assert!(repo.get("missing").is_err());
        assert!(VendorRepo::open(dir.path(), "../etc").is_err());
        Ok(())
    }
}
