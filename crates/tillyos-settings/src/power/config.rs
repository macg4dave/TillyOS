//! What each profile changes, per board.
//!
//! The values live in data files, not in the program: a board file chosen by
//! the device tree's compatible strings (shipped by the board's hardware
//! package, for Magneton `tillyos-basesystem`), then an administrator's
//! `/etc/tillyos/power.conf` on top, key by key. Without a board file the
//! built-in [`GENERIC`] limits apply. Normal is never configured: it is the
//! kernel's own state, restored from the values recorded before TillyOS
//! first changed anything this boot.
//!
//! The format is INI-like:
//!
//! ```text
//! [extreme]
//! cpu0.max = 1375 MHz     # the CPUFreq policy that has CPU 0
//! cpu.max = 70%           # every policy without its own cpuN.max
//! cpu.offline = 7         # CPUs to take offline, if hotpluggable
//! gpu.max = 50%
//! schedutil.rate_limit_us = 5000
//! vm.dirty_writeback_centisecs = 1500
//! sched.util_clamp_max = 768
//! brightness = 5%         # lowered once when the user picks the profile
//! desktop.animations = off
//! ```
//!
//! A key with an empty value removes the key set by an earlier file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, Result};
use tillyos::fsutil;

use super::Profile;

/// The limits used when no board file matches: modest caps that any
/// CPUFreq/devfreq system can take. Board files replace them entirely.
pub(crate) const GENERIC: &str = "\
[balanced]
cpu.max = 90%
gpu.max = 90%

[extreme]
cpu.max = 70%
gpu.max = 60%
vm.dirty_writeback_centisecs = 1500
brightness = 5%
desktop.animations = off
";

/// A frequency limit: a share of the hardware maximum, or a frequency.
/// Either is lowered to the nearest frequency the hardware offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Freq {
    Percent(u32),
    Khz(u64),
}

/// What one profile changes. Unset fields keep the kernel's value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ProfileConfig {
    /// Per-policy limits, keyed by a CPU in the policy.
    pub(crate) cpu_max: BTreeMap<u32, Freq>,
    /// The limit for policies without their own entry.
    pub(crate) cpu_max_all: Option<Freq>,
    pub(crate) cpu_offline: Vec<u32>,
    pub(crate) gpu_max: Option<Freq>,
    pub(crate) schedutil_rate_limit_us: Option<u32>,
    pub(crate) dirty_writeback_centisecs: Option<u32>,
    pub(crate) util_clamp_max: Option<u32>,
    /// Brightness, in percent of the maximum, set once on a user's switch.
    pub(crate) brightness_percent: Option<u32>,
    /// Turn the desktop's animations off while the profile is on.
    pub(crate) animations_off: bool,
}

/// Both configurable profiles, and the files they came from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) balanced: ProfileConfig,
    pub(crate) extreme: ProfileConfig,
    /// The files read, in order; empty for the built-in limits.
    pub(crate) sources: Vec<PathBuf>,
}

impl Config {
    pub(crate) fn profile(&self, profile: Profile) -> Option<&ProfileConfig> {
        match profile {
            Profile::Normal | Profile::Turbo => None,
            Profile::Balanced => Some(&self.balanced),
            Profile::Extreme => Some(&self.extreme),
        }
    }

    /// Load the configuration for a board with `compatibles` (most specific
    /// first): the first `<board_dir>/<compatible>.conf` that exists, or the
    /// generic limits, then `local` on top if it exists.
    pub(crate) fn load(board_dir: &Path, local: &Path, compatibles: &[String]) -> Result<Self> {
        let mut sources = Vec::new();
        let mut raw = Raw::default();
        let board = compatibles
            .iter()
            .filter(|name| is_safe_file_name(name))
            .map(|name| board_dir.join(format!("{name}.conf")))
            .find(|path| path.is_file());
        match board {
            Some(path) => {
                raw.merge(parse(&fsutil::read_text(&path)?).map_err(|e| at(&path, e))?);
                sources.push(path);
            }
            None => raw.merge(parse(GENERIC)?),
        }
        if local.is_file() {
            raw.merge(parse(&fsutil::read_text(local)?).map_err(|e| at(local, e))?);
            sources.push(local.to_path_buf());
        }
        let mut config = raw.validate()?;
        config.sources = sources;
        Ok(config)
    }

    /// The generic limits alone.
    pub(crate) fn generic() -> Result<Self> {
        let mut raw = Raw::default();
        raw.merge(parse(GENERIC)?);
        raw.validate()
    }
}

fn at(path: &Path, error: Error) -> Error {
    Error::invalid(format!("{}: {error}", path.display()))
}

/// A compatible string used as a file name: no path separators or dots
/// that could leave the directory.
fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b",-_.+".contains(&b))
}

/// Sections and keys as text, before validation; later files override.
#[derive(Debug, Default)]
struct Raw {
    sections: BTreeMap<String, BTreeMap<String, String>>,
}

impl Raw {
    fn merge(&mut self, other: Raw) {
        for (section, keys) in other.sections {
            let entry = self.sections.entry(section).or_default();
            for (key, value) in keys {
                if value.is_empty() {
                    entry.remove(&key);
                } else {
                    entry.insert(key, value);
                }
            }
        }
    }

    fn validate(self) -> Result<Config> {
        let mut config = Config::default();
        for (section, keys) in self.sections {
            let profile = match section.as_str() {
                "balanced" => &mut config.balanced,
                "extreme" => &mut config.extreme,
                "normal" => {
                    return Err(Error::invalid(
                        "[normal] cannot be configured: Normal restores the kernel's own settings",
                    ));
                }
                other => return Err(Error::invalid(format!("unknown section [{other}]"))),
            };
            for (key, value) in keys {
                set_key(profile, &key, &value)
                    .map_err(|e| Error::invalid(format!("[{section}] {key}: {e}")))?;
            }
        }
        Ok(config)
    }
}

fn set_key(profile: &mut ProfileConfig, key: &str, value: &str) -> Result<()> {
    match key {
        "cpu.max" => profile.cpu_max_all = Some(parse_freq(value)?),
        "cpu.offline" => profile.cpu_offline = parse_cpu_list(value)?,
        "gpu.max" => profile.gpu_max = Some(parse_freq(value)?),
        "schedutil.rate_limit_us" => {
            profile.schedutil_rate_limit_us = Some(parse_range(value, 1, 100_000)?);
        }
        "vm.dirty_writeback_centisecs" => {
            // Longer than 60 s risks too much unwritten data.
            profile.dirty_writeback_centisecs = Some(parse_range(value, 100, 6000)?);
        }
        "sched.util_clamp_max" => profile.util_clamp_max = Some(parse_range(value, 128, 1024)?),
        "desktop.animations" => {
            profile.animations_off = match value {
                "off" => true,
                "on" => false,
                _ => return Err(Error::invalid("use on or off")),
            };
        }
        "brightness" => {
            let percent = value
                .strip_suffix('%')
                .ok_or_else(|| Error::invalid("give the brightness as a percentage"))?;
            profile.brightness_percent = Some(parse_range(percent.trim(), 1, 100)?);
        }
        _ => {
            let cpu = key
                .strip_prefix("cpu")
                .and_then(|rest| rest.strip_suffix(".max"))
                .and_then(|n| n.parse::<u32>().ok())
                .ok_or_else(|| Error::invalid("unknown key"))?;
            profile.cpu_max.insert(cpu, parse_freq(value)?);
        }
    }
    Ok(())
}

fn parse_range(value: &str, min: u32, max: u32) -> Result<u32> {
    let n: u32 = value
        .parse()
        .map_err(|_| Error::invalid(format!("{value:?} is not a whole number")))?;
    if (min..=max).contains(&n) {
        Ok(n)
    } else {
        Err(Error::invalid(format!("{n} is outside {min}–{max}")))
    }
}

/// `70%`, `1375 MHz`, `1.4 GHz` or `1375000 kHz`.
pub(crate) fn parse_freq(value: &str) -> Result<Freq> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        // Below 10% no CPU or GPU stays usable.
        return parse_range(percent.trim(), 10, 100).map(Freq::Percent);
    }
    let (number, unit) = value
        .split_once(char::is_whitespace)
        .map(|(n, u)| (n, u.trim()))
        .ok_or_else(|| Error::invalid(format!("{value:?}: give a percentage or a unit")))?;
    let scale = match unit.to_ascii_lowercase().as_str() {
        "khz" => 1.0,
        "mhz" => 1_000.0,
        "ghz" => 1_000_000.0,
        _ => return Err(Error::invalid(format!("{unit:?}: use kHz, MHz or GHz"))),
    };
    let number: f64 = number
        .parse()
        .map_err(|_| Error::invalid(format!("{number:?} is not a number")))?;
    let khz = number * scale;
    if !(10_000.0..=10_000_000.0).contains(&khz) {
        return Err(Error::invalid(format!(
            "{value} is not a plausible frequency"
        )));
    }
    // In range, so the conversion is exact enough and cannot overflow.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Ok(Freq::Khz(khz.round() as u64))
}

/// `6 7`, `6,7` or `6-7`.
pub(crate) fn parse_cpu_list(value: &str) -> Result<Vec<u32>> {
    let mut cpus = Vec::new();
    for part in value.split([',', ' ']).filter(|p| !p.is_empty()) {
        let bad = || Error::invalid(format!("{part:?} is not a CPU number or range"));
        match part.split_once('-') {
            Some((a, b)) => {
                let (a, b): (u32, u32) =
                    (a.parse().map_err(|_| bad())?, b.parse().map_err(|_| bad())?);
                if a > b || b - a > 1024 {
                    return Err(bad());
                }
                cpus.extend(a..=b);
            }
            None => cpus.push(part.parse().map_err(|_| bad())?),
        }
    }
    cpus.sort_unstable();
    cpus.dedup();
    Ok(cpus)
}

fn parse(text: &str) -> Result<Raw> {
    let mut raw = Raw::default();
    let mut section: Option<String> = None;
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let error = |message: &str| Error::invalid(format!("line {}: {message}", number + 1));
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Some(name.trim().to_ascii_lowercase());
            raw.sections
                .entry(name.trim().to_ascii_lowercase())
                .or_default();
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| error("expected key = value"))?;
        let section = section
            .as_ref()
            .ok_or_else(|| error("key outside a [section]"))?;
        raw.sections
            .entry(section.clone())
            .or_default()
            .insert(key.trim().to_ascii_lowercase(), value.trim().to_owned());
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tillyos::fsutil::TempDir;

    #[test]
    fn the_generic_limits_are_valid() -> Result<()> {
        let config = Config::generic()?;
        assert_eq!(config.balanced.cpu_max_all, Some(Freq::Percent(90)));
        assert_eq!(config.extreme.brightness_percent, Some(5));
        Ok(())
    }

    #[test]
    fn frequencies_take_percentages_and_units() -> Result<()> {
        assert_eq!(parse_freq("70%")?, Freq::Percent(70));
        assert_eq!(parse_freq("1375 MHz")?, Freq::Khz(1_375_000));
        assert_eq!(parse_freq("1.4 GHz")?, Freq::Khz(1_400_000));
        assert_eq!(parse_freq("500000 kHz")?, Freq::Khz(500_000));
        for bad in ["5%", "1375", "1375 Hz", "abc MHz", "200 GHz"] {
            assert!(parse_freq(bad).is_err(), "{bad} accepted");
        }
        Ok(())
    }

    #[test]
    fn cpu_lists_take_ranges() -> Result<()> {
        assert_eq!(parse_cpu_list("6-7")?, vec![6, 7]);
        assert_eq!(parse_cpu_list("7, 6 6")?, vec![6, 7]);
        assert_eq!(parse_cpu_list("")?, Vec::<u32>::new());
        assert!(parse_cpu_list("7-6").is_err());
        Ok(())
    }

    #[test]
    fn unknown_keys_sections_and_normal_are_refused() {
        for text in [
            "[extreme]\ncpu.maxx = 50%\n",
            "[eco]\ncpu.max = 50%\n",
            "[normal]\ncpu.max = 50%\n",
            "cpu.max = 50%\n",
            "[extreme]\nvm.dirty_writeback_centisecs = 60001\n",
        ] {
            let result = parse(text).and_then(Raw::validate);
            assert!(result.is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn the_board_file_replaces_the_generic_limits_and_local_overrides_keys() -> Result<()> {
        let dir = TempDir::new("tillyos-power-config-")?;
        let boards = dir.path().join("boards");
        std::fs::create_dir(&boards).map_err(|e| Error::invalid(e.to_string()))?;
        fsutil::write(
            &boards.join("google,steelix.conf"),
            "[extreme]\ncpu0.max = 1375 MHz\ncpu.offline = 7\nbrightness = 5%\n",
        )?;
        let local = dir.path().join("power.conf");
        fsutil::write(&local, "[extreme]\ncpu.offline =\ngpu.max = 50%\n")?;
        let compatibles = vec![
            "../evil".to_owned(),
            "google,steelix-sku393216".to_owned(),
            "google,steelix".to_owned(),
            "mediatek,mt8186".to_owned(),
        ];
        let config = Config::load(&boards, &local, &compatibles)?;
        assert_eq!(config.sources.len(), 2);
        // Nothing from the generic limits leaks into the board's.
        assert_eq!(config.balanced, ProfileConfig::default());
        assert_eq!(config.extreme.cpu_max_all, None);
        assert_eq!(config.extreme.cpu_max.get(&0), Some(&Freq::Khz(1_375_000)));
        // The local file removed the offline list and added a GPU limit.
        assert!(config.extreme.cpu_offline.is_empty());
        assert_eq!(config.extreme.gpu_max, Some(Freq::Percent(50)));

        let none = Config::load(
            &dir.path().join("missing"),
            &dir.path().join("none"),
            &compatibles,
        )?;
        assert_eq!(none, Config::generic()?);
        Ok(())
    }
}
