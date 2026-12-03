//! Startup settings kept in the Chromebook's firmware: whether the
//! developer-mode screen may start USB drives and SD cards, and which it
//! starts by default. Both live in verified boot's RW_NVRAM log, which is
//! not write-protected, so they change without unlocking anything.
//!
//! Flash access is root only, through `flashrom`'s `linux_mtd` programmer.
//! Reading runs as `tillyos-settings firmware-status`; each change as
//! `tillyos-settings firmware <setting> <value>` (see [`crate::privileged`]).

mod flash;
mod fmap;
mod nvdata;

use tillyos::error::{Error, Result};

use flash::Flash;
use nvdata::{BootSettings, DefaultBoot};

const NVRAM: &str = "RW_NVRAM";
const FMAP: &str = "FMAP";

/// Every firmware setting this program shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FirmwareSettings {
    /// USB drives and SD cards may be started.
    pub(crate) external_boot: bool,
    /// The screen starts a USB drive or SD card by default.
    pub(crate) default_external: bool,
}

/// One setting the user changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FirmwareChange {
    ExternalBoot(bool),
    DefaultExternal(bool),
}

impl FirmwareChange {
    /// The setting and value the root side names this change by.
    pub(crate) fn as_args(self) -> [&'static str; 2] {
        match self {
            FirmwareChange::ExternalBoot(true) => ["external-boot", "on"],
            FirmwareChange::ExternalBoot(false) => ["external-boot", "off"],
            FirmwareChange::DefaultExternal(true) => ["default-boot", "external"],
            FirmwareChange::DefaultExternal(false) => ["default-boot", "internal"],
        }
    }

    /// The change `as_args` names, or `None` for anything else.
    pub(crate) fn from_args(setting: &str, value: &str) -> Option<Self> {
        Some(match (setting, value) {
            ("external-boot", "on") => FirmwareChange::ExternalBoot(true),
            ("external-boot", "off") => FirmwareChange::ExternalBoot(false),
            ("default-boot", "external") => FirmwareChange::DefaultExternal(true),
            ("default-boot", "internal") => FirmwareChange::DefaultExternal(false),
            _ => return None,
        })
    }
}

/// True on a Chromebook whose firmware flash Linux can reach. Needs no root.
pub(crate) fn is_available() -> bool {
    flash::programmer().is_ok()
}

/// Root side: read the settings from the flash.
pub(crate) fn read() -> Result<FirmwareSettings> {
    Ok(settings(nvdata::boot_settings(&record_from(
        &Flash::open()?.read(&[FMAP, NVRAM])?,
    )?)))
}

/// Root side: make one change, then read the flash back to check it.
pub(crate) fn apply(change: FirmwareChange) -> Result<()> {
    let flash = Flash::open()?;
    let mut image = flash.read(&[FMAP, NVRAM])?;
    let areas = fmap::parse(&image)?;
    let area = fmap::find(&areas, NVRAM)?;
    let (_, record) = nvdata::current(area.bytes(&image)?)?;
    let wanted = boot_settings_after(nvdata::boot_settings(&record), change);
    let new_record = nvdata::with_boot_settings(&record, wanted);
    if let Some(region) = nvdata::append(area.bytes(&image)?, &new_record)? {
        area.bytes_mut(&mut image)?.copy_from_slice(&region);
        flash.write(&image, NVRAM)?;
        if record_from(&flash.read(&[FMAP, NVRAM])?)? != new_record {
            return Err(Error::invalid("the firmware did not keep the change"));
        }
    }

    Ok(())
}

/// The boot settings after a change. Starting USB by default needs USB
/// starts allowed, so choosing it allows them; forbidding USB starts makes
/// internal storage the default. Either way the firmware is never left with
/// a default it refuses to start.
fn boot_settings_after(settings: BootSettings, change: FirmwareChange) -> BootSettings {
    match change {
        FirmwareChange::ExternalBoot(true) => BootSettings {
            external_boot: true,
            ..settings
        },
        FirmwareChange::ExternalBoot(false) => BootSettings {
            external_boot: false,
            default_boot: DefaultBoot::Internal,
        },
        FirmwareChange::DefaultExternal(true) => BootSettings {
            external_boot: true,
            default_boot: DefaultBoot::External,
        },
        FirmwareChange::DefaultExternal(false) => BootSettings {
            default_boot: DefaultBoot::Internal,
            ..settings
        },
    }
}

fn settings(boot: BootSettings) -> FirmwareSettings {
    FirmwareSettings {
        external_boot: boot.external_boot,
        default_external: boot.default_boot == DefaultBoot::External,
    }
}

fn record_from(image: &[u8]) -> Result<nvdata::Record> {
    let areas = fmap::parse(image)?;
    let (_, record) = nvdata::current(fmap::find(&areas, NVRAM)?.bytes(image)?)?;
    Ok(record)
}

/// The report `firmware-status` prints for the window: one `key=value` per
/// line, from closed sets.
pub(crate) fn status_report(settings: FirmwareSettings) -> String {
    format!(
        "external-boot={}\ndefault-boot={}\n",
        if settings.external_boot { "on" } else { "off" },
        if settings.default_external {
            "external"
        } else {
            "internal"
        },
    )
}

/// Parse `status_report`'s output. Every key must be present once.
pub(crate) fn parse_status(report: &str) -> Result<FirmwareSettings> {
    let (mut external_boot, mut default_external) = (None, None);
    for line in report.lines().filter(|line| !line.trim().is_empty()) {
        let (slot, value) = match line.split_once('=') {
            Some(("external-boot", "on")) => (&mut external_boot, true),
            Some(("external-boot", "off")) => (&mut external_boot, false),
            Some(("default-boot", "external")) => (&mut default_external, true),
            Some(("default-boot", "internal")) => (&mut default_external, false),
            _ => return Err(bad(line)),
        };
        if slot.replace(value).is_some() {
            return Err(bad(line));
        }
    }
    match (external_boot, default_external) {
        (Some(external_boot), Some(default_external)) => Ok(FirmwareSettings {
            external_boot,
            default_external,
        }),
        _ => Err(Error::invalid("firmware status: a setting is missing")),
    }
}

fn bad(line: &str) -> Error {
    Error::invalid(format!("firmware status: unexpected line {line:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [FirmwareChange; 4] = [
        FirmwareChange::ExternalBoot(true),
        FirmwareChange::ExternalBoot(false),
        FirmwareChange::DefaultExternal(true),
        FirmwareChange::DefaultExternal(false),
    ];

    #[test]
    fn arguments_round_trip() {
        for change in ALL {
            let [setting, value] = change.as_args();
            assert_eq!(FirmwareChange::from_args(setting, value), Some(change));
        }
        assert_eq!(FirmwareChange::from_args("boot-delay", "2s"), None);
        assert_eq!(FirmwareChange::from_args("external-boot", "yes"), None);
    }

    #[test]
    fn status_round_trips() -> Result<()> {
        for (external_boot, default_external) in
            [(false, false), (true, false), (true, true), (false, true)]
        {
            let settings = FirmwareSettings {
                external_boot,
                default_external,
            };
            assert_eq!(parse_status(&status_report(settings))?, settings);
        }
        assert!(parse_status("external-boot=on\n").is_err());
        assert!(parse_status("external-boot=on\nexternal-boot=off\n").is_err());
        assert!(parse_status("external-boot=on\ndefault-boot=internal\nboot-delay=2s\n").is_err());
        Ok(())
    }

    #[test]
    fn usb_default_and_usb_starts_stay_consistent() {
        let usb_on_internal = BootSettings {
            external_boot: true,
            default_boot: DefaultBoot::Internal,
        };
        let usb_off = BootSettings {
            external_boot: false,
            default_boot: DefaultBoot::Internal,
        };
        assert_eq!(
            boot_settings_after(usb_off, FirmwareChange::DefaultExternal(true)),
            BootSettings {
                external_boot: true,
                default_boot: DefaultBoot::External
            }
        );
        let usb_default =
            boot_settings_after(usb_on_internal, FirmwareChange::DefaultExternal(true));
        assert_eq!(
            boot_settings_after(usb_default, FirmwareChange::ExternalBoot(false)),
            usb_off
        );
    }

    #[test]
    fn reads_settings_from_an_image() -> Result<()> {
        let mut image =
            fmap::tests::image_with_fmap(8192, 0, &[("FMAP", 0, 1024), ("RW_NVRAM", 4096, 256)]);
        // Magneton's own record: USB starts on, internal storage by default.
        image[4096..4112].copy_from_slice(&[
            0x60, 0x10, 0x00, 0x00, 0x01, 0x02, 0x00, 0x00, 0x10, 0xfe, 0xff, 0x00, 0x00, 0xff,
            0xff, 0xbc,
        ]);
        assert_eq!(
            settings(nvdata::boot_settings(&record_from(&image)?)),
            FirmwareSettings {
                external_boot: true,
                default_external: false,
            }
        );
        Ok(())
    }
}
