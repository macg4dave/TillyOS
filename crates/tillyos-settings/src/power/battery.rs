//! The battery's health, its power use and its charge limit, for the Power
//! page and `power status`. Everything here only reads, as any user.
//!
//! The charge limit belongs to UPower, which GNOME Settings also uses
//! ("Preserve Battery Health"), so both show and change the same setting and
//! UPower restores it at startup. UPower offers it only for a battery whose
//! kernel driver has charge thresholds and that udev gives a CHARGE_LIMIT.

use std::path::Path;

use super::measure::Battery;

/// What the Power page shows about the battery.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Summary {
    /// Charge, 0–100 %.
    pub(crate) percent: Option<u8>,
    pub(crate) state: State,
    /// Today's full charge as a share of the design capacity, in percent.
    pub(crate) health: Option<u8>,
    pub(crate) cycles: Option<u32>,
    /// Average watts into or out of the battery, while charging or
    /// discharging.
    pub(crate) watts: Option<f64>,
    /// Hours at that rate until empty or, while charging, until charging
    /// stops: a projection, not a measurement.
    pub(crate) hours_left: Option<f64>,
    /// The watt-hours to go until then.
    pub(crate) energy_left: Option<f64>,
    /// Where charging stops, in percent, if that is below full.
    pub(crate) limit: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Discharging,
    /// Plugged in to a charger that supplies less than the computer uses.
    Draining,
    Charging,
    Full,
    /// Plugged in and not charging, such as at a charge limit.
    Holding,
    Unknown,
}

/// Plugged in, a smaller draw than this is an idle battery.
const DRAINING_WATTS: f64 = 1.0;

impl Summary {
    pub(crate) fn read(root: &Path) -> Option<Self> {
        let battery = Battery::find(root)?;
        Some(Summary {
            health: battery.health(),
            cycles: battery.cycles(),
            ..Self::charge(&battery)
        })
    }

    /// Without health and cycles: every value read is Smart Battery traffic
    /// through the embedded controller, and those two hardly ever change.
    pub(super) fn read_charge(root: &Path) -> Option<Self> {
        Battery::find(root).map(|battery| Self::charge(&battery))
    }

    fn charge(battery: &Battery) -> Self {
        let state = match battery.status().as_deref() {
            Some("Discharging") if battery.chargers_offline() => State::Discharging,
            Some("Charging") => State::Charging,
            Some("Full") => State::Full,
            Some("Not charging") => State::Holding,
            // Now, not on average: that still includes the time before the
            // charger was plugged in.
            Some("Discharging") if battery.watts().is_some_and(|w| w >= DRAINING_WATTS) => {
                State::Draining
            }
            // An idle battery with the charger plugged in.
            Some("Discharging") => State::Holding,
            _ => State::Unknown,
        };
        let limit = battery.end_threshold().filter(|limit| *limit < 100);
        let energy_left = match state {
            State::Discharging | State::Draining => battery.remaining_wh(),
            State::Charging => match battery.energy() {
                (Some(now), Some(full)) => {
                    Some(full * f64::from(limit.unwrap_or(100)) / 100.0 - now)
                        .filter(|wh| *wh > 0.0)
                }
                _ => None,
            },
            _ => None,
        };
        let watts = if matches!(
            state,
            State::Discharging | State::Draining | State::Charging
        ) {
            battery.average_watts().filter(|w| *w > 0.05)
        } else {
            None
        };
        let hours_left = energy_left.zip(watts).and_then(|(wh, w)| hours(wh, w));
        Summary {
            percent: battery.capacity(),
            state,
            health: None,
            cycles: None,
            watts,
            hours_left,
            energy_left,
            limit,
        }
    }

    /// One line for the Power page: health and charge cycles.
    pub(crate) fn health_text(&self) -> String {
        match (self.health, self.cycles) {
            (Some(health), Some(cycles)) => format!(
                "{health}% of original capacity · {cycles} charge {}",
                plural(cycles, "cycle", "cycles")
            ),
            (Some(health), None) => format!("{health}% of original capacity"),
            (None, Some(cycles)) => {
                format!("{cycles} charge {}", plural(cycles, "cycle", "cycles"))
            }
            (None, None) => String::new(),
        }
    }

    /// One line for the Power page: what the battery is doing now.
    pub(crate) fn use_text(&self) -> String {
        let percent = self.percent.map(|p| format!("{p}%")).unwrap_or_default();
        let state = match self.state {
            State::Discharging => match (self.watts, self.hours_left) {
                (Some(w), Some(h)) => {
                    format!("about {} left · using {w:.1} W", duration(h))
                }
                (Some(w), None) => format!("using {w:.1} W"),
                _ => "on battery".to_owned(),
            },
            State::Draining => match self.hours_left {
                Some(h) => format!(
                    "plugged in, but still draining · about {} left",
                    duration(h)
                ),
                None => "plugged in, but still draining".to_owned(),
            },
            State::Charging => match (self.hours_left, self.limit) {
                (Some(h), Some(limit)) => {
                    format!("charging · about {} until {limit}%", duration(h))
                }
                (Some(h), None) => format!("charging · about {} until full", duration(h)),
                _ => "charging".to_owned(),
            },
            State::Full => "fully charged".to_owned(),
            State::Holding => "plugged in, not charging".to_owned(),
            State::Unknown => String::new(),
        };
        match (percent.is_empty(), state.is_empty()) {
            (false, false) => format!("{percent} · {state}"),
            (false, true) => percent,
            (true, _) => state,
        }
    }

    /// Lines for `power status`.
    pub(crate) fn report(&self, limit: Option<u8>) -> String {
        let mut lines = vec![format!("Battery: {}", self.use_text())];
        let health = self.health_text();
        if !health.is_empty() {
            lines.push(format!("  health: {health}"));
        }
        lines.push(match limit {
            Some(100) => "  charge limit: none (kernel control available)".to_owned(),
            Some(end) => format!("  charge limit: {end}%"),
            None => "  charge limit: not supported by this kernel".to_owned(),
        });
        lines.join("\n")
    }
}

/// Watts into or out of the battery at this moment: jumpy, but right as soon
/// as the charger is plugged in or unplugged, when the average is not.
pub(super) fn watts_now(root: &Path) -> Option<f64> {
    Battery::find(root)?.watts()
}

/// The most watts the connected charger can supply, if it says.
pub(super) fn charger_watts(root: &Path) -> Option<f64> {
    Battery::find(root)?.charger_watts()
}

/// Hours that `watt_hours` last at `watts`, unless the draw is too small to
/// project from.
pub(super) fn hours(watt_hours: f64, watts: f64) -> Option<f64> {
    Some(watt_hours / watts).filter(|h| watts > 0.05 && h.is_finite() && *h < 100.0)
}

/// The kernel's charge limit for the battery: its end threshold, or None
/// when the driver offers no thresholds.
pub(crate) fn kernel_limit(root: &Path) -> Option<u8> {
    Battery::find(root)?.end_threshold()
}

fn plural<'a>(n: u32, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// Whole hours and minutes, rounded to five minutes: an estimate is no
/// more exact than that.
pub(super) fn hours_minutes(hours: f64) -> (u32, u32) {
    let minutes = ((hours * 60.0 / 5.0).round() * 5.0).max(5.0);
    // At most 100 hours (see `Summary::read`), so this fits.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let minutes = minutes as u32;
    (minutes / 60, minutes % 60)
}

/// "3 h 20 min"; minutes only under an hour.
fn duration(hours: f64) -> String {
    match hours_minutes(hours) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The limit UPower would apply, and whether it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ChargeLimit {
    pub(crate) enabled: bool,
    /// Charging stops here, in percent.
    pub(crate) end: u32,
}

/// The charge limit, or None when UPower cannot limit this battery
/// (no battery, no kernel support, or an older UPower).
pub(crate) fn charge_limit() -> tillyos::Result<Option<ChargeLimit>> {
    #[cfg(target_os = "linux")]
    return upower::charge_limit();
    #[cfg(not(target_os = "linux"))]
    Ok(None)
}

/// Turn the limit on or off. UPower keeps the choice and applies it again
/// at startup; polkit lets the user at the computer change it.
pub(crate) fn set_charge_limit(enabled: bool) -> tillyos::Result<()> {
    #[cfg(target_os = "linux")]
    return upower::set_charge_limit(enabled);
    #[cfg(not(target_os = "linux"))]
    Err(tillyos::Error::invalid(format!(
        "no charge limit to set to {enabled} on this system"
    )))
}

/// UPower's charge limit for the system battery, over the system bus.
#[cfg(target_os = "linux")]
mod upower {
    use std::collections::HashMap;

    use tillyos::error::{Error, Result};
    use zbus::blocking::Connection;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};

    use super::ChargeLimit;

    const SERVICE: &str = "org.freedesktop.UPower";
    const DEVICE: &str = "org.freedesktop.UPower.Device";
    /// UPower's device type for a battery.
    const BATTERY: u32 = 2;

    fn bus_error(error: zbus::Error) -> Error {
        Error::invalid(format!("UPower: {error}"))
    }

    fn properties(bus: &Connection, path: &OwnedObjectPath) -> Result<HashMap<String, OwnedValue>> {
        bus.call_method(
            Some(SERVICE),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "GetAll",
            &(DEVICE,),
        )
        .map_err(bus_error)?
        .body()
        .deserialize()
        .map_err(|error| Error::invalid(format!("UPower: {error}")))
    }

    fn get<T: TryFrom<OwnedValue>>(
        properties: &HashMap<String, OwnedValue>,
        key: &str,
    ) -> Option<T> {
        properties
            .get(key)
            .and_then(|value| value.try_clone().ok())
            .and_then(|value| T::try_from(value).ok())
    }

    /// The battery that powers the computer, with its properties.
    fn system_battery(
        bus: &Connection,
    ) -> Result<Option<(OwnedObjectPath, HashMap<String, OwnedValue>)>> {
        let devices: Vec<OwnedObjectPath> = bus
            .call_method(
                Some(SERVICE),
                "/org/freedesktop/UPower",
                Some(SERVICE),
                "EnumerateDevices",
                &(),
            )
            .map_err(bus_error)?
            .body()
            .deserialize()
            .map_err(|error| Error::invalid(format!("UPower: {error}")))?;
        for path in devices {
            let properties = properties(bus, &path)?;
            if get::<u32>(&properties, "Type") == Some(BATTERY)
                && get::<bool>(&properties, "PowerSupply") == Some(true)
            {
                return Ok(Some((path, properties)));
            }
        }
        Ok(None)
    }

    pub(super) fn charge_limit() -> Result<Option<ChargeLimit>> {
        let bus = Connection::system().map_err(bus_error)?;
        let Some((_, properties)) = system_battery(&bus)? else {
            return Ok(None);
        };
        if get::<bool>(&properties, "ChargeThresholdSupported") != Some(true) {
            return Ok(None);
        }
        Ok(Some(ChargeLimit {
            enabled: get(&properties, "ChargeThresholdEnabled").unwrap_or(false),
            end: get(&properties, "ChargeEndThreshold").unwrap_or(100),
        }))
    }

    pub(super) fn set_charge_limit(enabled: bool) -> Result<()> {
        let bus = Connection::system().map_err(bus_error)?;
        let Some((path, _)) = system_battery(&bus)? else {
            return Err(Error::invalid("UPower found no battery"));
        };
        bus.call_method(
            Some(SERVICE),
            &path,
            Some(DEVICE),
            "EnableChargeThreshold",
            &(enabled,),
        )
        .map_err(bus_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::caps::fake;
    use super::*;
    use tillyos::error::Result;
    use tillyos::fsutil::TempDir;

    /// Magneton's Smart Battery as sysfs shows it, in µAh and µV.
    fn smart_battery(root: &Path, status: &str) -> Result<()> {
        for (name, value) in [
            ("type", "Battery"),
            ("status", status),
            ("capacity", "76"),
            ("charge_full", "4035000"),
            ("charge_full_design", "4156000"),
            ("charge_now", "3082000"),
            ("energy_full", "48600000"),
            ("energy_full_design", "50060000"),
            ("energy_now", "37040000"),
            ("cycle_count", "113"),
            ("voltage_now", "12067000"),
            ("current_now", "-480000"),
            ("current_avg", "-200000"),
        ] {
            fake::file(
                root,
                &format!("sys/class/power_supply/sbs-6-000b/{name}"),
                value,
            )?;
        }
        fake::file(
            root,
            "sys/class/power_supply/CROS_USBPD_CHARGER0/type",
            "USB",
        )?;
        fake::file(
            root,
            "sys/class/power_supply/CROS_USBPD_CHARGER0/online",
            "0",
        )
    }

    #[test]
    fn health_cycles_and_projection_on_battery() -> Result<()> {
        let dir = TempDir::new("tillyos-battery-")?;
        smart_battery(dir.path(), "Discharging")?;
        let summary = Summary::read(dir.path()).ok_or_else(|| tillyos::Error::invalid("none"))?;
        assert_eq!(summary.health, Some(97));
        assert_eq!(summary.cycles, Some(113));
        assert_eq!(summary.state, State::Discharging);
        // The gauge's average current, not the momentary one.
        let watts = summary.watts.unwrap_or_default();
        assert!((watts - 2.4134).abs() < 0.001, "{watts}");
        assert_eq!(
            summary.health_text(),
            "97% of original capacity · 113 charge cycles"
        );
        assert_eq!(
            summary.use_text(),
            "76% · about 15 h 20 min left · using 2.4 W"
        );
        assert_eq!(kernel_limit(dir.path()), None);
        assert!(summary.report(None).contains("not supported"));
        Ok(())
    }

    #[test]
    fn plugged_in_shows_no_draw_and_the_kernel_limit() -> Result<()> {
        let dir = TempDir::new("tillyos-battery-")?;
        smart_battery(dir.path(), "Not charging")?;
        fake::file(
            dir.path(),
            "sys/class/power_supply/CROS_USBPD_CHARGER0/online",
            "1",
        )?;
        fake::file(
            dir.path(),
            "sys/class/power_supply/sbs-6-000b/charge_control_end_threshold",
            "80",
        )?;
        let summary = Summary::read(dir.path()).ok_or_else(|| tillyos::Error::invalid("none"))?;
        assert_eq!(summary.state, State::Holding);
        assert_eq!(summary.watts, None);
        assert_eq!(summary.use_text(), "76% · plugged in, not charging");
        assert_eq!(kernel_limit(dir.path()), Some(80));
        assert!(summary.report(Some(80)).contains("charge limit: 80%"));
        Ok(())
    }

    #[test]
    fn a_weak_charger_shows_that_the_battery_still_drains() -> Result<()> {
        let dir = TempDir::new("tillyos-battery-")?;
        smart_battery(dir.path(), "Discharging")?;
        fake::file(
            dir.path(),
            "sys/class/power_supply/CROS_USBPD_CHARGER0/online",
            "1",
        )?;
        let summary = Summary::read(dir.path()).ok_or_else(|| tillyos::Error::invalid("none"))?;
        assert_eq!(summary.state, State::Draining);
        assert_eq!(
            summary.use_text(),
            "76% · plugged in, but still draining · about 15 h 20 min left"
        );
        // A few milliwatts are an idle battery.
        fake::file(
            dir.path(),
            "sys/class/power_supply/sbs-6-000b/current_now",
            "-5000",
        )?;
        let summary = Summary::read(dir.path()).ok_or_else(|| tillyos::Error::invalid("none"))?;
        assert_eq!(summary.state, State::Holding);
        Ok(())
    }

    #[test]
    fn charging_projects_to_full_or_the_limit() -> Result<()> {
        let dir = TempDir::new("tillyos-battery-")?;
        smart_battery(dir.path(), "Charging")?;
        let battery = "sys/class/power_supply/sbs-6-000b";
        fake::file(dir.path(), &format!("{battery}/current_avg"), "1000000")?;
        // 48.6 Wh full, 37.04 Wh now, charging at 12.067 W.
        let summary = Summary::read(dir.path()).ok_or_else(|| tillyos::Error::invalid("none"))?;
        assert_eq!(
            summary.use_text(),
            "76% · charging · about 55 min until full"
        );
        fake::file(
            dir.path(),
            &format!("{battery}/charge_control_end_threshold"),
            "80",
        )?;
        let summary = Summary::read(dir.path()).ok_or_else(|| tillyos::Error::invalid("none"))?;
        assert_eq!(
            summary.use_text(),
            "76% · charging · about 10 min until 80%"
        );
        Ok(())
    }

    #[test]
    fn the_charger_rating_is_its_voltage_times_its_current() -> Result<()> {
        let dir = TempDir::new("tillyos-battery-")?;
        smart_battery(dir.path(), "Charging")?;
        let set = |name: &str, value: &str| {
            fake::file(
                dir.path(),
                &format!("sys/class/power_supply/CROS_USBPD_CHARGER0/{name}"),
                value,
            )
        };
        set("voltage_max_design", "5000000")?;
        set("current_max", "1500000")?;
        assert_eq!(charger_watts(dir.path()), None, "unplugged");
        set("online", "1")?;
        assert_eq!(charger_watts(dir.path()), Some(7.5));
        set("voltage_max_design", "20000000")?;
        set("current_max", "3000000")?;
        assert_eq!(charger_watts(dir.path()), Some(60.0));
        set("current_max", "0")?;
        assert_eq!(charger_watts(dir.path()), None, "not reported");
        Ok(())
    }

    #[test]
    fn missing_values_are_left_out() -> Result<()> {
        let dir = TempDir::new("tillyos-battery-")?;
        fake::file(dir.path(), "sys/class/power_supply/BAT0/type", "Battery")?;
        fake::file(dir.path(), "sys/class/power_supply/BAT0/status", "Charging")?;
        let summary = Summary::read(dir.path()).ok_or_else(|| tillyos::Error::invalid("none"))?;
        assert_eq!(summary.health_text(), "");
        assert_eq!(summary.use_text(), "charging");
        assert!(Summary::read(&dir.path().join("nothing")).is_none());
        Ok(())
    }

    #[test]
    fn durations_round_to_five_minutes() {
        assert_eq!(duration(0.01), "5 min");
        assert_eq!(duration(0.5), "30 min");
        assert_eq!(duration(2.0), "2 h");
        assert_eq!(duration(15.33), "15 h 20 min");
    }
}
