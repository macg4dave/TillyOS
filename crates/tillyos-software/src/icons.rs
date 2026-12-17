//! Finding an app's icon without shipping any: an installed app's own icon
//! from the hicolor theme or `/usr/share/pixmaps`, otherwise the icon
//! Debian's AppStream metadata has for its package. APT downloads that
//! metadata with the package lists when `appstream` is installed (GNOME
//! Software and KDE Discover need it), as `PACKAGE_ICON.png` files in
//! `swcatalog/icons/ORIGIN/SIZE/`. The window draws a letter for an app
//! with neither.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Theme sizes to try, largest first; the window shows icons at 48 px and
/// twice that on a high-density screen.
const THEME_SIZES: [&str; 5] = ["256x256", "128x128", "96x96", "64x64", "48x48"];
/// AppStream icon sizes, in order of preference.
const CACHE_SIZES: [&str; 3] = ["128x128", "64x64", "48x48"];
/// Where AppStream icon caches live, below the root.
const CACHES: [&str; 4] = [
    "var/lib/swcatalog/icons",
    "usr/share/swcatalog/icons",
    "var/lib/app-info/icons",
    "var/cache/app-info/icons",
];

pub(crate) struct Finder {
    root: PathBuf,
    /// AppStream icons by package.
    cache: BTreeMap<String, PathBuf>,
}

impl Finder {
    /// Read the AppStream icon caches below `root` (`/` on a real system).
    pub(crate) fn new(root: &Path) -> Self {
        let mut cache = BTreeMap::new();
        // Least preferred first, so the preferred size and origin win.
        for size in CACHE_SIZES.iter().rev() {
            for base in CACHES.iter().rev() {
                let Ok(origins) = std::fs::read_dir(root.join(base)) else {
                    continue;
                };
                for origin in origins.flatten() {
                    let Ok(files) = std::fs::read_dir(origin.path().join(size)) else {
                        continue;
                    };
                    for file in files.flatten() {
                        let name = file.file_name();
                        let Some(name) = name.to_str() else { continue };
                        if let Some((package, _)) = name
                            .strip_suffix(".png")
                            .and_then(|stem| stem.split_once('_'))
                        {
                            cache.insert(package.to_owned(), file.path());
                        }
                    }
                }
            }
        }
        Finder {
            root: root.to_owned(),
            cache,
        }
    }

    /// The best icon for an app with icon name `icon` whose main package is
    /// `package`.
    pub(crate) fn find(&self, icon: Option<&str>, package: &str) -> Option<PathBuf> {
        icon.and_then(|name| self.themed(name))
            .or_else(|| self.cache.get(package).cloned())
    }

    fn themed(&self, name: &str) -> Option<PathBuf> {
        let hicolor = self.root.join("usr/share/icons/hicolor");
        let pixmaps = self.root.join("usr/share/pixmaps");
        std::iter::once(hicolor.join(format!("scalable/apps/{name}.svg")))
            .chain(
                THEME_SIZES
                    .iter()
                    .map(|size| hicolor.join(format!("{size}/apps/{name}.png"))),
            )
            .chain([
                pixmaps.join(format!("{name}.svg")),
                pixmaps.join(format!("{name}.png")),
            ])
            .find(|path| path.is_file())
    }
}

const PACK: &str = "e3c713bb5bbebee05e5e6da6b2a4aa495d834c4bb49553bf27dfc82b4f21fbd9";

fn cache_path() -> Option<PathBuf> {
    let absolute = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = absolute("XDG_CACHE_HOME").or_else(|| absolute("HOME").map(|p| p.join(".cache")))?;
    Some(base.join("tillyos-software").join(PACK))
}

/// Run on a worker. Publish the whole pack atomically so concurrent windows
/// never see an incomplete download. No network request on a cache hit.
pub(crate) fn prepare() -> Option<PathBuf> {
    use tillyos::fsutil::{TempDir, sha256_file};
    use tillyos::process::Cmd;

    let dest = cache_path()?;
    if dest.is_dir() {
        return Some(dest);
    }
    let stage = TempDir::new_in(dest.parent()?, "download-").ok()?;
    let archive = stage.path().join("icons.tar.gz");
    let url = format!(
        "https://raw.githubusercontent.com/macg4dave/TillyOS/main/images/software-centre/{PACK}.tar.gz"
    );
    Cmd::new("/usr/lib/apt/apt-helper")
        .args(["-o", "Acquire::https::Timeout=15", "download-file", &url])
        .arg(&archive)
        .arg(format!("SHA256:{PACK}"))
        .run()
        .ok()?;
    if sha256_file(&archive).ok()? != PACK {
        return None;
    }
    let images = stage.path().join("icons");
    std::fs::create_dir(&images).ok()?;
    Cmd::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(&images)
        .args([
            "--no-same-owner",
            "--wildcards",
            "--no-wildcards-match-slash",
            "*.png",
        ])
        .run()
        .ok()?;
    if std::fs::rename(&images, &dest).is_err() && !dest.is_dir() {
        return None;
    }
    Some(dest)
}

#[cfg(test)]
mod tests {
    use tillyos::error::{IoContext, Result};
    use tillyos::fsutil::{TempDir, write};

    use super::*;

    #[test]
    fn pinned_catalogue_pack() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let pack = root.join(format!("images/software-centre/{PACK}.tar.gz"));
        assert_eq!(tillyos::fsutil::sha256_file(&pack)?, PACK);
        let list = tillyos::process::Cmd::new("tar")
            .arg("-tzf")
            .arg(pack)
            .text()?;
        for app in tillyos::apps::Catalogue::load(&root.join("apps/catalogue.toml"))?.apps {
            let name = format!("{}.png", app.id);
            assert!(list.lines().any(|line| line == name), "{name}");
        }
        Ok(())
    }

    fn touch(root: &Path, path: &str) -> Result<()> {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        write(&path, "")
    }

    #[test]
    fn installed_icons_then_appstream() -> Result<()> {
        let dir = TempDir::new("tillyos-software-icons-")?;
        let root = dir.path();
        touch(root, "usr/share/icons/hicolor/48x48/apps/vlc.png")?;
        touch(root, "usr/share/icons/hicolor/128x128/apps/vlc.png")?;
        touch(root, "usr/share/pixmaps/geany.png")?;
        touch(
            root,
            "var/lib/swcatalog/icons/debian-trixie-main/64x64/gimp_gimp.png",
        )?;
        touch(
            root,
            "var/lib/swcatalog/icons/debian-trixie-main/128x128/gimp_gimp.png",
        )?;
        touch(
            root,
            "var/lib/swcatalog/icons/debian-trixie-main/64x64/vlc_vlc.png",
        )?;
        let finder = Finder::new(root);
        assert_eq!(
            finder.find(Some("vlc"), "vlc"),
            Some(root.join("usr/share/icons/hicolor/128x128/apps/vlc.png"))
        );
        assert_eq!(
            finder.find(Some("geany"), "geany"),
            Some(root.join("usr/share/pixmaps/geany.png"))
        );
        assert_eq!(
            finder.find(Some("gimp"), "gimp"),
            Some(root.join("var/lib/swcatalog/icons/debian-trixie-main/128x128/gimp_gimp.png"))
        );
        assert_eq!(finder.find(None, "tmux"), None);
        Ok(())
    }
}
