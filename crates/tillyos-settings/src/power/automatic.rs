//! Automatic is a selection, never a fourth set of hardware settings.
//! Only explicit user choices touch persistent storage.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]
use std::path::Path;
use std::time::{Duration, Instant};
use tillyos::error::{Error, Result};
use tillyos::process::Cmd;

use super::engine::{Kernel, Saved, Store, SystemKernel, Verdict};
use super::{Context, LOCK, Profile, effective, last_change, measure::Battery, ppd, session};

use super::Defaults;

const SERVICE: &str = "tillyos-power-auto.service";
const SAMPLE: Duration = Duration::from_secs(3);
/// The longest a battery reading is reused.
const STALE: Duration = Duration::from_secs(30);
/// Samples that read the battery again after a UPower event.
const RECHECKS: u8 = 3;

#[derive(Clone, Copy, Default)]
struct Supply {
    battery: bool,
    percent: Option<u8>,
}

fn supply(root: &Path) -> Supply {
    let (battery, percent) = Battery::find(root).map_or((false, None), |b| b.supply());
    Supply { battery, percent }
}

/// The supply as last read. Reading the battery's status and charge costs a
/// few milliseconds of Smart Battery traffic through the embedded controller,
/// and the charge changes by about 1% in minutes. So read it again only
/// after a UPower event (charger changes), for the next few samples after
/// one (sysfs can lag the signal), or when the last reading is `STALE`.
#[derive(Default)]
struct SupplyCache {
    last: Option<(Instant, Supply)>,
    recheck: u8,
}

impl SupplyCache {
    fn get(&mut self, now: Instant, event: bool, read: impl FnOnce() -> Supply) -> Supply {
        if event {
            self.recheck = RECHECKS;
        }
        match self.last {
            Some((at, supply)) if self.recheck == 0 && now.duration_since(at) < STALE => supply,
            _ => {
                self.recheck = self.recheck.saturating_sub(1);
                let supply = read();
                self.last = Some((now, supply));
                supply
            }
        }
    }
}

pub(super) fn initial(context: &Context) -> Profile {
    Policy {
        defaults: Defaults::load(&context.store),
        ..Policy::default()
    }
    .decide(supply(&context.root), None, false, Duration::ZERO)
    .0
}

#[derive(Default)]
struct Policy {
    defaults: Defaults,
    low: bool,
    // Start unarmed. Booting or restarting the service on a nearly empty
    // battery must not dim a panel the user already adjusted.
    armed: bool,
    quiet: Duration,
    busy: Duration,
    boost_left: Duration,
    reading: bool,
}

impl Policy {
    fn decide(
        &mut self,
        power: Supply,
        load: Option<u64>,
        media: bool,
        elapsed: Duration,
    ) -> (Profile, bool) {
        if power.percent.is_some_and(|p| p >= 13) {
            self.armed = true;
        }
        if !power.battery {
            *self = Self {
                armed: self.armed,
                defaults: self.defaults,
                ..Self::default()
            };
            return (self.defaults.charging, false);
        }
        if let Some(percent) = power.percent {
            self.low = percent <= 10 || (self.low && percent < 13);
        }
        if self.low {
            let dim = self.armed && power.percent.is_some_and(|p| p <= 10);
            self.armed &= !dim;
            self.busy = Duration::ZERO;
            self.boost_left = Duration::ZERO;
            self.quiet = Duration::ZERO;
            self.reading = false;
            return (Profile::Extreme, dim);
        }
        if media {
            self.reading = false;
            self.quiet = Duration::ZERO;
            self.busy = Duration::ZERO;
            self.boost_left = Duration::ZERO;
            return (self.defaults.playback, false);
        }
        if let Some(load) = load {
            if load >= 55 {
                self.busy += elapsed;
                if self.busy >= Duration::from_secs(6) {
                    self.boost_left = Duration::from_secs(15);
                }
            } else {
                self.busy = Duration::ZERO;
                self.boost_left = self.boost_left.saturating_sub(elapsed);
            }
            if load <= 5 {
                self.quiet += elapsed;
                self.reading |= self.quiet >= Duration::from_secs(60);
            } else {
                self.quiet = Duration::ZERO;
                if load >= 10 {
                    self.reading = false;
                }
            }
        }
        let target = if !self.boost_left.is_zero() {
            self.defaults.busy
        } else if self.reading {
            self.defaults.quiet
        } else {
            self.defaults.battery
        };
        (target, false)
    }
}

fn ticks(stat: &str) -> Option<(u64, u64)> {
    let mut line = stat.lines().next()?.split_whitespace();
    if line.next()? != "cpu" {
        return None;
    }
    let mut total = 0u64;
    let mut idle = 0u64;
    let mut count = 0;
    for (index, value) in line.take(8).enumerate() {
        let ticks = value.parse::<u64>().ok()?;
        total = total.checked_add(ticks)?;
        if matches!(index, 3 | 4) {
            idle += ticks;
        }
        count += 1;
    }
    (count >= 5).then_some((total, idle))
}

fn utilization(old: (u64, u64), new: (u64, u64)) -> Option<u64> {
    let total = new.0.checked_sub(old.0)?;
    let idle = new.1.checked_sub(old.1)?;
    total
        .checked_sub(idle)?
        .checked_mul(100)?
        .checked_div(total)
}

// Only the aggregate line is used. Avoid allocating and parsing the
// per-CPU and interrupt tables on each wakeup.
fn aggregate(file: impl std::io::Read) -> Option<(u64, u64)> {
    use std::io::BufRead;
    let mut line = String::new();
    std::io::BufReader::with_capacity(256, file)
        .read_line(&mut line)
        .ok()?;
    ticks(&line)
}

// Walk the current ALSA devices lazily so hotplug remains visible and
// the first running stream ends the scan.
fn playback(root: &Path) -> bool {
    fn entries(
        dir: &Path,
        prefix: &'static str,
    ) -> impl Iterator<Item = std::path::PathBuf> + use<> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(move |e| e.file_name().to_string_lossy().starts_with(prefix))
            .map(|e| e.path())
    }
    entries(&root.join("proc/asound"), "card")
        .flat_map(|card| entries(&card, "pcm"))
        .filter(|pcm| pcm.to_string_lossy().ends_with('p'))
        .flat_map(|pcm| entries(&pcm, "sub"))
        .any(|sub| std::fs::read_to_string(sub.join("status")).is_ok_and(|s| s.contains("RUNNING")))
}

fn apply(context: &Context, kernel: &dyn Kernel, target: Profile, previous: Profile) -> Result<()> {
    let outcome = context.apply_or_recover(kernel, target, previous);
    context.record(&outcome)?;
    if outcome.result == Verdict::Failed {
        return Err(Error::invalid(
            outcome
                .error
                .unwrap_or_else(|| "automatic power change failed".into()),
        ));
    }
    Ok(())
}

pub(super) fn select(context: &Context, kernel: &dyn Kernel) -> Result<()> {
    let saved = Saved::load(&context.store.saved);
    let previous = effective(&context.store, saved);
    let target = initial(context);
    // The service waits on the same transaction lock before reading the
    // choice. Type=simple means start returns before that first read.
    Cmd::new("systemctl").args(["start", SERVICE]).run()?;
    apply(context, kernel, target, previous)?;
    if let Err(error) = Saved::default().save(&context.store.saved) {
        context.record(&context.apply(kernel, previous))?;
        return Err(error);
    }
    if let Err(error) = ppd::follow_tillyos(target) {
        eprintln!("tillyos-settings: {error}");
    }
    Ok(())
}

pub(super) fn stop() {
    if let Err(error) = Cmd::new("systemctl")
        .args(["--no-block", "stop", SERVICE])
        .run()
    {
        eprintln!("tillyos-settings: {error}");
    }
}

fn dim_once(context: &Context, kernel: &dyn Kernel) -> Result<()> {
    let (Some(panel), Some(percent)) = (
        &context.caps.backlight,
        context.config.extreme.brightness_percent,
    ) else {
        return Ok(());
    };
    let path = panel.dir.join("brightness");
    let current = kernel
        .read(&path)?
        .parse()
        .map_err(|_| Error::invalid("invalid brightness"))?;
    if let Some(level) = session::lowered_brightness(current, panel.max, percent) {
        kernel.write(&path, &level.to_string())?;
    }
    Ok(())
}

// UPower announces charger changes on the system bus. The signal only
// wakes the sampler. The kernel supplies the actual battery readings.
#[cfg(target_os = "linux")]
pub(super) fn on_supply_event(notify: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let Ok(bus) = zbus::blocking::Connection::system() else {
            return;
        };
        let rule = "type='signal',sender='org.freedesktop.UPower',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='/org/freedesktop/UPower'";
        let Ok(events) = zbus::blocking::MessageIterator::for_match_rule(rule, &bus, Some(8))
        else {
            return;
        };
        for signal in events {
            if signal.is_err() {
                break;
            }
            notify();
        }
    });
}

#[cfg(target_os = "linux")]
pub(crate) fn monitor() -> Result<()> {
    let store = Store::system();
    let mut policy = Policy::default();
    let mut previous = None;
    let mut sampled = Instant::now();
    let (tx, events) = std::sync::mpsc::sync_channel(1);
    on_supply_event(move || {
        let _ = tx.try_send(());
    });
    let mut first = true;
    let mut cache = SupplyCache::default();
    let mut event = false;
    loop {
        {
            let _lock = crate::privileged::lock_at(Path::new(LOCK))?;
            let saved = Saved::load(&store.saved);
            if !saved.automatic {
                return Ok(());
            }
            let root = Path::new("/");
            policy.defaults = Defaults::load(&store);
            let now = Instant::now();
            let power = cache.get(now, event, || supply(root));
            let elapsed = now.duration_since(sampled);
            let next = if power.battery {
                std::fs::File::open("/proc/stat").ok().and_then(aggregate)
            } else {
                None
            };
            let load = previous.zip(next).and_then(|(a, b)| utilization(a, b));
            previous = next;
            sampled = now;
            let (target, dim) = policy.decide(
                power,
                load,
                power.battery && playback(root),
                elapsed.min(SAMPLE),
            );
            let last = last_change(&store);
            let current = super::active_profile(saved, last.as_ref());
            let changed = current != target || last.is_none_or(|o| o.result == Verdict::Failed);
            if changed || dim {
                let context = Context::system();
                if changed {
                    apply(&context, &SystemKernel, target, current)?;
                }
                if dim && let Err(error) = dim_once(&context, &SystemKernel) {
                    eprintln!("tillyos-settings: {error}");
                }
            }
            if (changed || first)
                && let Err(error) = ppd::follow_tillyos(target)
            {
                eprintln!("tillyos-settings: {error}");
            }
            first = false;
        }
        // A charger event can arrive before sysfs reflects the new supply.
        // Recheck on the same cadence even when the last sample showed AC.
        event = match events.recv_timeout(SAMPLE) {
            Ok(()) => true,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => false,
            // No UPower signals: read the battery at every sample, as before.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(SAMPLE);
                true
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::super::{caps::fake, restore, tests::context};
    use super::*;
    use tillyos::fsutil::{self, TempDir};

    fn battery(percent: u8) -> Supply {
        Supply {
            battery: true,
            percent: Some(percent),
        }
    }

    #[test]
    fn custom_modes_persist_and_reset_independently() -> Result<()> {
        let dir = TempDir::new("tillyos-defaults-")?;
        let ctx = context(dir.path())?;
        let store = &ctx.store;
        Saved::default()
            .choose(Profile::Extreme)
            .save(&store.saved)?;
        for (key, value) in [
            ("charging", "balanced"),
            ("battery", "normal"),
            ("quiet", "balanced"),
            ("playback", "normal"),
            ("busy", "extreme"),
        ] {
            Defaults::update(store, key, value)?;
        }
        assert!(Defaults::update(store, "unknown", "normal").is_err());
        assert!(Defaults::update(store, "battery", "automatic").is_err());
        assert_eq!(initial(&ctx), Profile::Balanced);
        let mut policy = Policy {
            defaults: Defaults::load(store),
            ..Policy::default()
        };
        let mut step =
            |charge, load, media| policy.decide(battery(charge), Some(load), media, SAMPLE).0;
        assert_eq!(step(50, 20, false), Profile::Normal);
        for _ in 0..20 {
            step(50, 1, false);
        }
        assert_eq!(step(50, 1, false), Profile::Balanced);
        assert_eq!(step(50, 1, true), Profile::Normal);
        step(50, 90, false);
        assert_eq!(step(50, 90, false), Profile::Extreme);
        assert_eq!(step(10, 1, true), Profile::Extreme);
        Defaults::update(store, "reset", "all")?;
        assert_eq!(Defaults::load(store), Defaults::default());
        assert_eq!(Saved::load(&store.saved).profile, Profile::Extreme);
        Ok(())
    }

    #[test]
    fn boost_requires_sustained_load_and_expires() {
        let mut policy = Policy::default();
        let mut sample = |level| policy.decide(battery(75), Some(level), false, SAMPLE).0;
        assert_eq!(sample(90), Profile::Balanced);
        assert_eq!(sample(5), Profile::Balanced);
        assert_eq!(sample(70), Profile::Balanced);
        assert_eq!(sample(70), Profile::Normal);
        for _ in 0..4 {
            assert_eq!(sample(20), Profile::Normal);
        }
        assert_eq!(sample(20), Profile::Balanced);
    }

    #[test]
    fn reading_yields_to_media_and_charger() {
        let mut policy = Policy::default();
        for _ in 0..19 {
            assert_eq!(
                policy.decide(battery(50), Some(3), false, SAMPLE).0,
                Profile::Balanced
            );
        }
        assert_eq!(
            policy.decide(battery(50), Some(3), false, SAMPLE).0,
            Profile::Extreme
        );
        assert_eq!(
            policy.decide(battery(50), Some(7), false, SAMPLE).0,
            Profile::Extreme
        );
        assert_eq!(
            policy.decide(battery(50), Some(3), true, SAMPLE).0,
            Profile::Balanced
        );
        assert_eq!(
            policy.decide(battery(10), Some(95), true, SAMPLE).0,
            Profile::Extreme
        );
        assert_eq!(
            policy.decide(Supply::default(), None, true, SAMPLE).0,
            Profile::Normal
        );
        assert_eq!(
            policy.decide(battery(21), Some(2), false, SAMPLE).0,
            Profile::Balanced
        );
    }

    #[test]
    fn low_battery_hysteresis_and_single_dim() {
        let mut policy = Policy::default();
        let mut step = |percent| policy.decide(battery(percent), Some(30), false, SAMPLE);
        assert_eq!(step(9), (Profile::Extreme, false));
        assert_eq!(step(12), (Profile::Extreme, false));
        assert_eq!(step(13), (Profile::Balanced, false));
        assert_eq!(step(20), (Profile::Balanced, false));
        assert_eq!(step(10), (Profile::Extreme, true));
        for percent in [10, 9, 11, 10, 8] {
            assert!(!step(percent).1);
        }
        assert!(!step(13).1);
        assert!(step(9).1);
    }

    #[test]
    fn the_battery_is_read_after_events_and_when_stale() {
        let mut cache = SupplyCache::default();
        let start = Instant::now();
        let mut reads = 0;
        let mut at = |cache: &mut SupplyCache, seconds, event, percent| {
            cache
                .get(start + Duration::from_secs(seconds), event, || {
                    reads += 1;
                    battery(percent)
                })
                .percent
        };
        assert_eq!(at(&mut cache, 0, false, 50), Some(50));
        // Reused until stale.
        assert_eq!(at(&mut cache, 3, false, 49), Some(50));
        assert_eq!(at(&mut cache, 27, false, 49), Some(50));
        assert_eq!(at(&mut cache, 30, false, 49), Some(49));
        // An event reads now and at the next samples, in case sysfs lags.
        assert_eq!(at(&mut cache, 33, true, 48), Some(48));
        assert_eq!(at(&mut cache, 36, false, 47), Some(47));
        assert_eq!(at(&mut cache, 39, false, 46), Some(46));
        assert_eq!(at(&mut cache, 42, false, 45), Some(46));
        // The closure's borrow of `reads` ends at its last call.
        assert_eq!(reads, 5);
    }

    #[test]
    fn cpu_and_audio_counters() -> Result<()> {
        let dir = TempDir::new("tillyos-demand-")?;
        let start = ticks("cpu 1 0 3 4 2 0 0 0 0").ok_or_else(|| Error::invalid("ticks"))?;
        assert_eq!(utilization(start, (110, 46)), Some(60));
        assert_eq!(utilization(start, start), None);
        assert_eq!(utilization(start, (0, 0)), None);
        assert_eq!(ticks("cpu 1 2"), None);
        assert_eq!(
            aggregate(&b"cpu 1 0 3 4 2 0 0 0 7\ncpu0 12 4 5 6 7\n"[..]),
            Some(start)
        );
        assert_eq!(ticks("cpu 18446744073709551615 1 2 3 4"), None);
        fake::file(
            dir.path(),
            "proc/asound/card0/pcm0c/sub0/status",
            "state: RUNNING",
        )?;
        assert!(!playback(dir.path()));
        fake::file(
            dir.path(),
            "proc/asound/card0/pcm0p/sub0/status",
            "state: RUNNING",
        )?;
        assert!(playback(dir.path()));
        Ok(())
    }

    #[test]
    fn automatic_survives_reboot_and_manual_selection_wins() -> Result<()> {
        let dir = TempDir::new("tillyos-automatic-")?;
        let root = dir.path();
        let context = context(root)?;
        let path = &context.store.saved;
        assert!(Saved::load(path).automatic);
        assert_eq!(initial(&context), Profile::Normal);
        fake::file(root, "sys/class/power_supply/BAT0/type", "Battery")?;
        fake::file(root, "sys/class/power_supply/BAT0/status", "Discharging")?;
        fake::file(root, "sys/class/power_supply/BAT0/capacity", "76")?;
        assert_eq!(initial(&context), Profile::Balanced);
        Saved::default().save(path)?;
        restore(&context, &SystemKernel, false)?;
        assert_eq!(
            effective(&context.store, Saved::load(path)),
            Profile::Balanced
        );
        fake::file(root, "sys/class/power_supply/BAT0/capacity", "8")?;
        restore(&context, &SystemKernel, false)?;
        assert_eq!(
            effective(&context.store, Saved::load(path)),
            Profile::Extreme
        );
        let panel = root.join("sys/class/backlight/backlight_lcd0/brightness");
        assert_eq!(SystemKernel.read(&panel)?, "577");
        dim_once(&context, &SystemKernel)?;
        assert_eq!(SystemKernel.read(&panel)?, "52");
        SystemKernel.write(&panel, "360")?;
        restore(&context, &SystemKernel, false)?;
        assert_eq!(SystemKernel.read(&panel)?, "360");
        fake::file(root, "sys/class/power_supply/AC/online", "1")?;
        assert_eq!(initial(&context), Profile::Normal);
        fsutil::replace_file(path, "profile=balanced\nprevious=normal\n")?;
        assert!(!Saved::load(path).automatic);
        restore(&context, &SystemKernel, false)?;
        assert_eq!(
            last_change(&context.store).map(|o| o.profile),
            Some(Profile::Balanced)
        );
        Ok(())
    }
}
