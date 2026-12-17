use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil::{TempDir, path_occupied, read_text, sha256_file, walk, write};
use tillyos::process::Cmd;

use super::{apt, arch, assert, package};

const THEME: &str = "/usr/share/desktop-base/tillyos-theme";
const PLASMA: &str = "/usr/share/wallpapers/TillyOS";
const BACKGROUND: &str = "org.gnome.desktop.background";
const INTERFACE: &str = "org.gnome.desktop.interface";
const LIGHT: &str = "picture-uri";
const DARK: &str = "picture-uri-dark";
const ACCENT: &str = "accent-color";
const CURSOR: &str = "cursor-size";
const AUTOSTART: &str = "/etc/xdg/autostart/org.tillyos.FirstRun.desktop";
const POLICY: &str = "/usr/share/polkit-1/actions/org.tillyos.settings.policy";
const SETTINGS: &str = "/usr/bin/tillyos-settings";
const GRUB: [&str; 2] = [
    "/usr/share/images/desktop-base/desktop-grub.png",
    "/usr/share/desktop-base/grub_background.sh",
];

const PLASMA_UPDATE: &str =
    "/usr/share/plasma/shells/org.kde.plasma.desktop/contents/updates/tillyos-default-wallpaper.js";
const SDDM_THEME_USER: &str = "/usr/share/sddm/themes/debian-breeze/theme.conf.user";

/// TillyOS Plasma wallpaper packages: directories (not the TillyOS link) in
/// /usr/share/wallpapers whose metadata names the TillyOS contributors.
fn kde_packages() -> Result<Vec<PathBuf>> {
    let root = Path::new("/usr/share/wallpapers");
    let mut found = Vec::new();
    if !root.is_dir() {
        return Ok(found);
    }
    for entry in fs::read_dir(root).at(root)? {
        let dir = entry.at(root)?.path();
        let metadata = dir.join("metadata.json");
        if dir.is_symlink() || !metadata.is_file() {
            continue;
        }
        if read_text(&metadata)?.contains("\"TillyOS contributors\"") {
            found.push(dir);
        }
    }
    found.sort();
    Ok(found)
}

/// The images of a Plasma wallpaper package, light and dark.
fn kde_images(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut images = Vec::new();
    for style in ["images", "images_dark"] {
        let contents = dir.join("contents").join(style);
        if contents.is_dir() {
            for entry in fs::read_dir(&contents).at(&contents)? {
                images.push(entry.at(&contents)?.path());
            }
        }
    }
    Ok(images)
}

/// KDE Plasma and SDDM after tillyos-branding is installed: SDDM's Debian
/// Breeze theme finds a TillyOS background and logo, and Plasma's update
/// script gives a default desktop one of the installed SVG wallpapers.
fn kde_and_sddm() -> Result<()> {
    // sddm-theme-debian-breeze's theme.conf names these two files.
    let background = canonical("/usr/share/desktop-base/active-theme/login/background-nologo.svg")?;
    assert(
        Path::new(&background).is_file() && background.starts_with(THEME),
        format!("SDDM background {background} is not a TillyOS wallpaper"),
    )?;
    let conf = read_text(Path::new(SDDM_THEME_USER))?;
    let logo = conf
        .lines()
        .find_map(|line| line.strip_prefix("logo="))
        .ok_or_else(|| Error::invalid("SDDM theme override sets no logo"))?;
    let logo = canonical(logo)?;
    assert(
        logo.starts_with("/usr/share/tillyos/vendor-logos/") && logo.ends_with(".svg"),
        format!("SDDM logo {logo} is not the TillyOS lockup"),
    )?;

    let script = read_text(Path::new(PLASMA_UPDATE))?;
    let list = script
        .lines()
        .find_map(|line| line.strip_prefix("const wallpapers = ["))
        .and_then(|rest| rest.strip_suffix("];"))
        .ok_or_else(|| Error::invalid("Plasma update script lists no wallpapers"))?;
    let ids: Vec<&str> = list
        .split(',')
        .map(|id| id.trim().trim_matches('"'))
        .collect();
    assert(
        ids.len() > 1 && ids.first() == Some(&"TillyOS"),
        format!("Plasma update script offers too few wallpapers: {list}"),
    )?;
    let packages = kde_packages()?;
    for id in &ids {
        let dir = Path::new("/usr/share/wallpapers").join(id);
        let images = kde_images(&dir)?;
        assert(
            dir.join("metadata.json").is_file()
                && !images.is_empty()
                && images
                    .iter()
                    .all(|image| image.extension().is_some_and(|e| e == "svg") && image.is_file()),
            format!("Plasma wallpaper {id} is not an SVG wallpaper package"),
        )?;
    }
    // Every packaged wallpaper is offered, and only SVG ones are packaged here.
    let mut offered: Vec<_> = ids
        .iter()
        .skip(1)
        .map(|id| Path::new("/usr/share/wallpapers").join(id))
        .collect();
    offered.sort();
    assert(
        offered == packages,
        format!("Plasma wallpapers {packages:?} differ from the script's {list}"),
    )
}

fn alternative(name: &str) -> Result<String> {
    Cmd::new("update-alternatives")
        .args(["--query", name])
        .text()?
        .lines()
        .find_map(|line| line.strip_prefix("Value: "))
        .map(str::to_owned)
        .ok_or_else(|| Error::invalid(format!("Missing {name} alternative")))
}

fn canonical(path: &str) -> Result<String> {
    Ok(fs::canonicalize(path)
        .at(Path::new(path))?
        .to_string_lossy()
        .into())
}

fn gsettings() -> Cmd {
    Cmd::new("gsettings").env("GSETTINGS_BACKEND", "memory")
}

fn user() -> Cmd {
    Cmd::new("gsettings")
        .env("HOME", "/root/user")
        .env("GSETTINGS_BACKEND", "keyfile")
}

fn get(command: Cmd, schema: &str, key: &str) -> Result<String> {
    Ok(command.args(["get", schema, key]).text()?.trim_end().into())
}

fn equal(actual: &str, expected: &str, subject: &str) -> Result<()> {
    assert(
        actual == expected,
        format!("{subject}: expected {expected}, got {actual}"),
    )
}

fn user_preferences() -> Result<()> {
    for (schema, key, value) in [
        (BACKGROUND, LIGHT, "'file:///root/user/own.png'"),
        (BACKGROUND, DARK, "'file:///root/user/own-dark.png'"),
        (INTERFACE, ACCENT, "'green'"),
    ] {
        equal(&get(user(), schema, key)?, value, key)?;
    }
    Ok(())
}

pub(super) fn x11() -> Result<()> {
    let path = Path::new(SETTINGS);
    let mut child = Command::new(path)
        .env("SLINT_BACKEND", "winit-software")
        .spawn()
        .at(path)?;
    let ready = Cmd::new("timeout")
        .args([
            "15",
            "xdotool",
            "search",
            "--sync",
            "--onlyvisible",
            "--name",
            "^TillyOS Settings$",
        ])
        .run();
    let running = child.try_wait().at(path);
    let _ = child.kill();
    child.wait().at(path)?;
    ready?;
    assert(
        running?.is_none(),
        "Settings quit before its X11 window could be checked",
    )
}

fn settings(packages: &Path) -> Result<()> {
    let package = package(packages, "tillyos-settings", &arch()?)?;
    apt()
        .args(["install", "-y", "-qq", "--no-install-recommends"])
        .arg(package)
        .args(["xvfb", "xauth", "xdotool"])
        .stream()?;
    let autostart = read_text(Path::new(AUTOSTART))?;
    assert(
        Path::new(SETTINGS).is_file()
            && Path::new(POLICY).is_file()
            && autostart
                .lines()
                .any(|line| line == "Exec=tillyos-settings first-run")
            && !autostart
                .lines()
                .any(|line| line.starts_with("AutostartCondition=")),
        "Settings first-run integration is incomplete",
    )?;
    let config = TempDir::new("tillyos-settings-config-")?;
    let stamp = config.path().join("tillyos/first-run");
    fs::create_dir_all(&stamp).at(&stamp)?;
    write(&stamp.join("desktop-xfce.done"), [])?;
    Cmd::new(SETTINGS)
        .arg("first-run")
        .env("XDG_CURRENT_DESKTOP", "XFCE")
        .env("XDG_CONFIG_HOME", config.path())
        .run()?;
    let executable = std::env::current_exe().at(Path::new("tillyos"))?;
    Cmd::new("xvfb-run")
        .arg("-a")
        .arg(executable)
        .args(["package", "test", "branding-x11"])
        .stream()?;
    Cmd::new("dpkg")
        .args(["--purge", "tillyos-settings"])
        .stream()?;
    for file in [SETTINGS, POLICY, AUTOSTART] {
        assert(
            !path_occupied(Path::new(file))?,
            format!("{file} remains after Settings purge"),
        )?;
    }
    Ok(())
}

fn install(package: &Path) -> Result<()> {
    Cmd::new("dpkg").arg("-i").arg(package).stream()
}

fn remove(package: &str) -> Result<()> {
    Cmd::new("dpkg").args(["-r", package]).stream()
}

fn select_theme(arguments: &[&str]) -> Result<String> {
    Ok(Cmd::new("plymouth-set-default-theme")
        .args(arguments)
        .text()?
        .trim_end()
        .into())
}

fn plymouth_hook() -> Result<TempDir> {
    let directory = TempDir::new("tillyos-test-initramfs-")?;
    Cmd::new("/usr/share/initramfs-tools/hooks/plymouth")
        .env("DESTDIR", directory.path())
        .env("MODULES", "list")
        .env("verbose", "n")
        .env("version", "none")
        .stream()?;
    Ok(directory)
}

pub(super) fn run(packages: &Path) -> Result<()> {
    let branding = package(packages, "tillyos-branding", "all")?;
    let plymouth = package(packages, "tillyos-plymouth-theme", "all")?;
    let wallpapers = package(packages, "tillyos-wallpapers", "all")?;
    apt().args(["update", "-qq"]).stream()?;
    settings(packages)?;
    apt()
        .args([
            "install",
            "-y",
            "-qq",
            "--no-install-recommends",
            "desktop-base",
            "plymouth",
            "libglib2.0-bin",
            "gsettings-desktop-schemas",
        ])
        .stream()?;

    let theme_before = alternative("desktop-theme")?;
    let logos_before = alternative("vendor-logos")?;
    let plasma_before = alternative("desktop-plasma5-wallpaper")?;
    let grub = GRUB.map(canonical);
    let [first, second] = grub;
    let grub_before = [first?, second?];
    let releases = [
        "/etc/os-release",
        "/usr/lib/os-release",
        "/etc/debian_version",
    ];
    let fingerprints = || {
        releases
            .iter()
            .map(|file| sha256_file(Path::new(file)))
            .collect::<Result<Vec<_>>>()
    };
    let release_before = fingerprints()?;
    let light_before = get(gsettings(), BACKGROUND, LIGHT)?;
    let dark_before = get(gsettings(), BACKGROUND, DARK)?;
    let accent_before = get(gsettings(), INTERFACE, ACCENT)?;
    let plymouth_before = select_theme(&[])?;
    for (schema, key, value) in [
        (BACKGROUND, LIGHT, "'file:///root/user/own.png'"),
        (BACKGROUND, DARK, "'file:///root/user/own-dark.png'"),
        (INTERFACE, ACCENT, "'green'"),
    ] {
        user().args(["set", schema, key, value]).run()?;
    }
    install(&branding)?;
    equal(&alternative("desktop-theme")?, THEME, "desktop-theme")?;
    equal(
        &alternative("vendor-logos")?,
        "/usr/share/tillyos/vendor-logos",
        "vendor-logos",
    )?;
    for path in ["/usr/share/wallpapers/DebianTheme", PLASMA] {
        equal(&canonical(path)?, &format!("{THEME}/wallpaper"), path)?;
    }
    for file in [
        "metadata.json",
        "contents/images/1920x1080.svg",
        "contents/images_dark/1920x1080.svg",
    ] {
        assert(
            Path::new(PLASMA).join(file).is_file(),
            format!("Plasma wallpaper lacks {file}"),
        )?;
    }
    kde_and_sddm()?;
    for (link, before) in GRUB.iter().zip(&grub_before) {
        equal(&canonical(link)?, before, link)?;
    }
    assert(
        fingerprints()? == release_before,
        "Debian identification changed",
    )?;
    equal(
        &canonical("/usr/share/images/desktop-base/desktop-background")?,
        &format!("{THEME}/wallpaper/contents/images/1920x1080.svg"),
        "Desktop wallpaper",
    )?;
    for link in [
        "/usr/share/images/desktop-base/desktop-background.xml",
        "/usr/share/images/desktop-base/desktop-lockscreen.xml",
        "/usr/share/images/desktop-base/login-background.svg",
        "/usr/share/images/vendor-logos/logo-text-version-64.png",
    ] {
        let target = canonical(link)?;
        assert(
            Path::new(&target).is_file()
                && (Path::new(&target).starts_with(THEME)
                    || Path::new(&target).starts_with("/usr/share/tillyos")),
            format!("{link} does not resolve to a TillyOS asset"),
        )?;
    }
    for file in walk(Path::new(THEME))?.into_iter().filter(|file| {
        file.file_name()
            .is_some_and(|name| name == "gnome-background.xml")
    }) {
        let file = Path::new(THEME).join(file);
        let text = read_text(&file)?;
        let document = roxmltree::Document::parse(&text)
            .map_err(|error| Error::invalid(format!("{}: {error}", file.display())))?;
        for entry in document
            .descendants()
            .filter(|node| node.has_tag_name("size"))
        {
            let path = entry.text().unwrap_or_default();
            assert(
                Path::new(path).is_file(),
                format!("{} names missing image {path}", file.display()),
            )?;
        }
    }
    for size in ["64x64", "128x128", "256x256", "scalable"] {
        for variant in ["", "-symbolic", "-white"] {
            let extension = if size == "scalable" { "svg" } else { "png" };
            let link = format!(
                "/usr/share/icons/vendor/{size}/emblems/emblem-vendor{variant}.{extension}"
            );
            equal(
                &canonical(&link)?,
                &format!("/usr/share/tillyos/emblems/{size}/emblem-tillyos{variant}.{extension}"),
                &link,
            )?;
        }
    }
    equal(
        &get(gsettings(), BACKGROUND, DARK)?,
        &format!("'file://{THEME}/wallpaper/contents/images_dark/1920x1080.svg'"),
        "Default dark wallpaper",
    )?;
    equal(
        &get(gsettings(), BACKGROUND, LIGHT)?,
        &light_before,
        "Default light wallpaper",
    )?;
    equal(
        &get(gsettings(), INTERFACE, ACCENT)?,
        "'purple'",
        "Default accent",
    )?;
    equal(
        &get(gsettings(), INTERFACE, CURSOR)?,
        "48",
        "Default pointer size",
    )?;
    user_preferences()?;
    for file in Cmd::new("dpkg")
        .args(["-L", "tillyos-branding"])
        .text()?
        .lines()
    {
        let path = Path::new(file);
        if path.is_dir() && !path.is_symlink() {
            continue;
        }
        let owners = Cmd::new("dpkg").args(["-S", file]).text()?;
        assert(
            owners
                .split_once(':')
                .is_some_and(|(owner, _)| owner == "tillyos-branding"),
            format!("{file} has unexpected owners: {owners}"),
        )?;
    }

    let emerald = "/usr/share/desktop-base/emerald-theme";
    let alternatives = || Cmd::new("update-alternatives");
    alternatives()
        .args(["--set", "desktop-theme", emerald])
        .run()?;
    alternatives()
        .args(["--set", "vendor-logos", &logos_before])
        .run()?;
    install(&branding)?;
    equal(&alternative("desktop-theme")?, emerald, "Manual theme")?;
    equal(
        &alternative("vendor-logos")?,
        &logos_before,
        "Manual vendor logos",
    )?;
    equal(
        &canonical("/usr/share/wallpapers/DebianTheme")?,
        &format!("{emerald}/wallpaper"),
        "Manual Plasma wallpaper",
    )?;
    equal(
        &canonical(PLASMA)?,
        &format!("{THEME}/wallpaper"),
        "Selectable TillyOS wallpaper",
    )?;
    user_preferences()?;
    for name in ["desktop-theme", "vendor-logos"] {
        alternatives().args(["--auto", name]).run()?;
    }
    equal(&alternative("desktop-theme")?, THEME, "Automatic theme")?;
    remove("tillyos-branding")?;
    for (name, expected) in [
        ("desktop-theme", &theme_before),
        ("vendor-logos", &logos_before),
        ("desktop-plasma5-wallpaper", &plasma_before),
    ] {
        equal(&alternative(name)?, expected, name)?;
    }
    for path in [
        PLASMA,
        THEME,
        "/usr/share/tillyos",
        PLASMA_UPDATE,
        SDDM_THEME_USER,
    ] {
        assert(
            !path_occupied(Path::new(path))?,
            format!("{path} remains after branding removal"),
        )?;
    }
    assert(
        kde_packages()?.is_empty(),
        "TillyOS Plasma wallpapers remain after branding removal",
    )?;
    equal(
        &get(gsettings(), BACKGROUND, DARK)?,
        &dark_before,
        "Restored dark wallpaper",
    )?;
    equal(
        &get(gsettings(), INTERFACE, ACCENT)?,
        &accent_before,
        "Restored accent",
    )?;
    user_preferences()?;
    assert(
        Path::new(&canonical(
            "/usr/share/images/vendor-logos/logo-text-version-64.png",
        )?)
        .is_file(),
        "Debian logo is missing",
    )?;

    install(&wallpapers)?;
    let list = PathBuf::from("/usr/share/gnome-background-properties/tillyos-wallpapers.xml");
    let xml = read_text(&list)?;
    let document = roxmltree::Document::parse_with_options(
        &xml,
        roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        },
    )
    .map_err(|error| Error::invalid(error.to_string()))?;
    assert(
        document
            .descendants()
            .any(|node| node.has_tag_name("wallpaper")),
        "The package lists no wallpapers",
    )?;
    for entry in document
        .descendants()
        .filter(|node| node.has_tag_name("filename"))
    {
        let image = entry.text().unwrap_or_default();
        assert(
            Path::new(image).is_file()
                && Cmd::new("dpkg")
                    .args(["-S", image])
                    .text()?
                    .starts_with("tillyos-wallpapers:"),
            format!("Unowned or missing wallpaper {image}"),
        )?;
    }
    // KDE Plasma lists the wallpapers tillyos-branding does not (the
    // illustrated PNG scenes) as its own wallpaper packages.
    let scenes = kde_packages()?;
    assert(
        !scenes.is_empty(),
        "tillyos-wallpapers has no Plasma wallpaper packages",
    )?;
    for dir in &scenes {
        let metadata = dir.join("metadata.json");
        assert(
            Cmd::new("dpkg")
                .arg("-S")
                .arg(&metadata)
                .text()?
                .starts_with("tillyos-wallpapers:")
                && !kde_images(dir)?.is_empty(),
            format!("{} is not a complete Plasma wallpaper", dir.display()),
        )?;
    }
    user_preferences()?;
    equal(
        &get(gsettings(), BACKGROUND, DARK)?,
        &dark_before,
        "Default dark wallpaper after wallpaper install",
    )?;
    remove("tillyos-wallpapers")?;
    assert(
        kde_packages()?.is_empty(),
        "Plasma wallpaper packages remain after tillyos-wallpapers removal",
    )?;
    assert(
        !list.exists() && !Path::new("/usr/share/backgrounds/tillyos").exists(),
        "Wallpaper assets remain",
    )?;

    apt()
        .args([
            "install",
            "-y",
            "-qq",
            "--no-install-recommends",
            "initramfs-tools",
            "plymouth-label",
        ])
        .stream()?;
    install(&plymouth)?;
    assert(
        select_theme(&["--list"])?
            .lines()
            .any(|theme| theme == "tillyos"),
        "TillyOS Plymouth theme is missing",
    )?;
    equal(
        &select_theme(&[])?,
        &plymouth_before,
        "Theme selection before opt-in",
    )?;
    select_theme(&["tillyos"])?;
    equal(&select_theme(&[])?, "tillyos", "Opted-in theme")?;
    {
        let initramfs = plymouth_hook()?;
        for file in ["tillyos.plymouth", "tillyos.script", "logo.png"] {
            assert(
                initramfs
                    .path()
                    .join("usr/share/plymouth/themes/tillyos")
                    .join(file)
                    .is_file(),
                format!("initramfs lacks {file}"),
            )?;
        }
        assert(
            walk(initramfs.path())?.iter().any(|file| {
                file.file_name()
                    .is_some_and(|name| name == "label-pango.so")
            }),
            "initramfs lacks label-pango.so",
        )?;
    }
    install(&plymouth)?;
    equal(
        &select_theme(&[])?,
        "tillyos",
        "Theme selection after upgrade",
    )?;
    remove("tillyos-plymouth-theme")?;
    assert(
        !Path::new("/usr/share/plymouth/themes/tillyos").exists(),
        "Plymouth assets remain",
    )?;
    equal(&select_theme(&[])?, &plymouth_before, "Plymouth fallback")?;
    plymouth_hook()?;
    select_theme(&["--reset"])?;
    assert(
        Cmd::new("dpkg").arg("--audit").output()?.is_empty(),
        "dpkg audit reports problems",
    )
}
