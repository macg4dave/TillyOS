//! Xfce's GTK appearance setting, shared by the panel and GTK applications.

use tillyos::error::Result;
use tillyos::process::Cmd;

const CHANNEL: &str = "xsettings";
const PROPERTY: &str = "/Net/ThemeName";
const LIGHT: &str = "Adwaita";
const DARK: &str = "Adwaita-dark";

fn theme() -> Result<String> {
    Cmd::new("xfconf-query")
        .args(["--channel", CHANNEL, "--property", PROPERTY])
        .text()
}

pub(super) fn is_available() -> bool {
    theme().is_ok()
}

pub(super) fn is_dark() -> Result<bool> {
    Ok(theme()?.trim().to_ascii_lowercase().ends_with("-dark"))
}

pub(super) fn set_dark(dark: bool) -> Result<()> {
    Cmd::new("xfconf-query")
        .args([
            "--channel",
            CHANNEL,
            "--property",
            PROPERTY,
            "--set",
            if dark { DARK } else { LIGHT },
        ])
        .run()
}
