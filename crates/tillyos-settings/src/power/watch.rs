//! `tillyos-settings power watch`: the battery and power mode, for a
//! desktop's battery indicator.
//!
//! Prints one line of tab-separated `key=value` fields at the start and
//! whenever one changes, until its standard input closes (the desktop that
//! started it has gone). One waiting process costs less than starting this
//! program for every reading. It sleeps between readings, ten seconds on
//! battery, and wakes at once when UPower reports a charger change or the
//! power mode changes.
//!
//! - `state`: `discharging`, `draining` (plugged in, but the charger supplies
//!   too little), `charging`, `full`, `holding`, `unknown`, or `none` without
//!   a battery;
//! - `percent`: the charge, if known;
//! - `time`: the time left, such as `4h 25m`, if it can be estimated: until
//!   empty or, while charging, until charging stops;
//! - `limit`: the percentage where charging stops, with the `time` to it, if
//!   that is below full;
//! - `slow_charger`: the watts the charger can supply, if that is too few;
//! - `mode`: the chosen mode, and `profile`, the one in force. Both are left
//!   out on a computer without power modes.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use super::battery::{State, Summary, hours, hours_minutes};
use super::{Current, Profile};

const ON_BATTERY: Duration = Duration::from_secs(10);
/// Plugged in, reading costs no battery, and unplugging shows soon even if
/// UPower does not report it.
const PLUGGED_IN: Duration = Duration::from_secs(5);
const NO_BATTERY: Duration = Duration::from_secs(60);
/// After a change, sysfs can lag UPower's signal, and the first estimates
/// improve with each reading.
const RECHECK: Duration = Duration::from_secs(2);
const RECHECKS: u8 = 5;
/// The battery reports its current averaged over a minute. Until that minute
/// has passed, the average still includes charging or sleep.
const SETTLE: Duration = Duration::from_secs(60);

/// A charger that can supply less than this is slow.
const SLOW_WATTS: f64 = 10.0;
/// Every charger starts at a few watts and agrees on more within a second or
/// two.
const CHARGER_SETTLE: Duration = Duration::from_secs(4);

/// Tells a slow charger from one that has only just been plugged in.
#[derive(Default)]
struct SlowCharger {
    since: Option<Instant>,
}

impl SlowCharger {
    /// The charger's watts, once they have stayed too low for long enough.
    fn update(&mut self, now: Instant, watts: Option<f64>) -> Option<f64> {
        let Some(watts) = watts.filter(|watts| *watts < SLOW_WATTS) else {
            self.since = None;
            return None;
        };
        let since = *self.since.get_or_insert(now);
        (now.duration_since(since) >= CHARGER_SETTLE).then_some(watts)
    }
}

/// The time until empty or charged. While the battery's own average is out of date, it comes
/// from the mean of the momentary draws read since the change.
#[derive(Default)]
struct Estimate {
    state: Option<State>,
    settling_until: Option<Instant>,
    watts: f64,
    readings: u32,
}

impl Estimate {
    /// Note the state. True if an estimate has to start again: the charger
    /// was plugged in or unplugged, or the computer slept.
    fn restarts(&mut self, now: Instant, state: State, slept: bool) -> bool {
        let turned = matches!(
            state,
            State::Discharging | State::Draining | State::Charging
        ) && self.state.is_some_and(|before| before != state);
        self.state = Some(state);
        if !(turned || slept) {
            return false;
        }
        self.settling_until = Some(now + SETTLE);
        self.watts = 0.0;
        self.readings = 0;
        true
    }

    fn hours_left(
        &mut self,
        now: Instant,
        battery: &Summary,
        watts_now: impl FnOnce() -> Option<f64>,
    ) -> Option<f64> {
        if self.settling_until.is_none_or(|until| now >= until) {
            return battery.hours_left;
        }
        let energy = battery.energy_left?;
        if let Some(watts) = watts_now() {
            self.watts += watts;
            self.readings += 1;
        }
        hours(energy, self.watts / f64::from(self.readings))
    }
}
/// `4h 25m`, or `25m` under an hour.
fn short(hours: f64) -> String {
    match hours_minutes(hours) {
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}

fn line(
    battery: Option<&Summary>,
    hours_left: Option<f64>,
    slow_charger: Option<f64>,
    mode: Option<(bool, Profile)>,
) -> String {
    let mut line = String::from("state=");
    line.push_str(match battery.map(|battery| battery.state) {
        None => "none",
        Some(State::Discharging) => "discharging",
        Some(State::Draining) => "draining",
        Some(State::Charging) => "charging",
        Some(State::Full) => "full",
        Some(State::Holding) => "holding",
        Some(State::Unknown) => "unknown",
    });
    if let Some(percent) = battery.and_then(|battery| battery.percent) {
        let _ = write!(line, "\tpercent={percent}");
    }
    if let Some(hours) = hours_left {
        let _ = write!(line, "\ttime={}", short(hours));
        if let Some(limit) = battery
            .filter(|battery| battery.state == State::Charging)
            .and_then(|battery| battery.limit)
        {
            let _ = write!(line, "\tlimit={limit}");
        }
    }
    if let Some(watts) = slow_charger {
        let _ = write!(line, "\tslow_charger={}", (watts * 10.0).round() / 10.0);
    }
    if let Some((automatic, profile)) = mode {
        let profile = profile.as_str();
        let chosen = if automatic { "automatic" } else { profile };
        let _ = write!(line, "\tmode={chosen}\tprofile={profile}");
    }
    line
}

#[cfg(target_os = "linux")]
enum Event {
    Supply,
    Mode,
}

/// Report until standard input closes.
#[cfg(target_os = "linux")]
pub(crate) fn run() {
    use std::io::Write as _;
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::SystemTime;

    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(0);
    });
    let (tx, events) = mpsc::channel();
    let supply = tx.clone();
    super::automatic::on_supply_event(move || {
        let _ = supply.send(Event::Supply);
    });
    // Watch before the first reading, so no change falls between the two.
    // `tx` stays here: the channel never disconnects.
    if let Err(error) = on_mode_change(tx.clone()) {
        // The mode is still read along with the battery.
        eprintln!("tillyos-settings: power mode changes: {error}");
    }

    let modes = super::is_available();
    let root = Path::new("/");
    let mut estimate = Estimate::default();
    let mut printed = String::new();
    let mut battery = None;
    let mut hours_left = None;
    let mut charger = SlowCharger::default();
    let mut slow_charger = None;
    let mut rechecks = 0u8;
    let mut due = Instant::now();
    let mut last = (due, SystemTime::now());
    loop {
        let now = Instant::now();
        if now >= due {
            // The monotonic clock stops in suspend and the wall clock does not.
            let wall = SystemTime::now();
            let slept = wall
                .duration_since(last.1)
                .is_ok_and(|passed| passed > now.duration_since(last.0) + Duration::from_secs(3));
            last = (now, wall);
            battery = Summary::read_charge(root);
            let state = battery.as_ref().map(|battery| battery.state);
            if estimate.restarts(now, state.unwrap_or(State::Unknown), slept) {
                rechecks = RECHECKS;
            }
            hours_left = battery.as_ref().and_then(|battery| {
                estimate.hours_left(now, battery, || super::battery::watts_now(root))
            });
            slow_charger = charger.update(now, super::battery::charger_watts(root));
            due = now
                + if rechecks > 0 {
                    rechecks -= 1;
                    RECHECK
                } else {
                    match state {
                        None => NO_BATTERY,
                        Some(State::Discharging) => ON_BATTERY,
                        Some(_) => PLUGGED_IN,
                    }
                };
        }
        let mode = modes.then(|| {
            let Current {
                automatic, profile, ..
            } = super::current();
            (automatic, profile)
        });
        let next = line(battery.as_ref(), hours_left, slow_charger, mode);
        if next != printed {
            let mut out = std::io::stdout().lock();
            if writeln!(out, "{next}").and_then(|()| out.flush()).is_err() {
                return;
            }
            printed = next;
        }
        if let Ok(event) = events.recv_timeout(due.saturating_duration_since(Instant::now())) {
            for event in std::iter::once(event).chain(events.try_iter()) {
                if matches!(event, Event::Supply) {
                    rechecks = RECHECKS;
                    due = Instant::now();
                }
            }
        }
    }
}

/// Send `Event::Mode` when the root helper replaces one of its state files.
#[cfg(target_os = "linux")]
fn on_mode_change(tx: std::sync::mpsc::Sender<Event>) -> std::io::Result<()> {
    use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

    let store = super::Store::system();
    let notify = inotify::init(CreateFlags::CLOEXEC)?;
    for directory in [store.saved.parent(), store.status.parent()]
        .into_iter()
        .flatten()
    {
        // `fsutil::replace_file` publishes each file with a rename.
        inotify::add_watch(&notify, directory, WatchFlags::MOVED_TO)?;
    }
    std::thread::spawn(move || {
        let mut buffer = [std::mem::MaybeUninit::uninit(); 1024];
        let mut reader = inotify::Reader::new(notify, &mut buffer);
        while reader.next().is_ok() {
            if tx.send(Event::Mode).is_err() {
                return;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(state: State, hours_left: Option<f64>) -> Summary {
        Summary {
            percent: Some(69),
            state,
            health: None,
            cycles: None,
            watts: None,
            hours_left,
            energy_left: matches!(state, State::Discharging | State::Charging).then_some(30.0),
            limit: Some(80),
        }
    }

    #[test]
    fn lines_name_the_time_and_the_chosen_and_active_modes() {
        let draining = battery(State::Discharging, None);
        assert_eq!(
            line(
                Some(&draining),
                Some(4.41),
                None,
                Some((true, Profile::Balanced))
            ),
            "state=discharging\tpercent=69\ttime=4h 25m\tmode=automatic\tprofile=balanced"
        );
        assert_eq!(
            line(Some(&draining), None, None, Some((false, Profile::Extreme))),
            "state=discharging\tpercent=69\tmode=extreme\tprofile=extreme"
        );
        assert_eq!(
            line(Some(&battery(State::Full, None)), None, None, None),
            "state=full\tpercent=69"
        );
        assert_eq!(
            line(
                Some(&battery(State::Charging, None)),
                Some(1.5),
                Some(7.5),
                None
            ),
            "state=charging\tpercent=69\ttime=1h 30m\tlimit=80\tslow_charger=7.5"
        );
        assert_eq!(
            line(
                Some(&battery(State::Draining, None)),
                Some(7.0),
                Some(2.5),
                None
            ),
            "state=draining\tpercent=69\ttime=7h 00m\tslow_charger=2.5"
        );
        assert_eq!(line(None, None, None, None), "state=none");
    }

    #[test]
    fn a_charger_is_slow_only_once_its_low_power_has_lasted() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut charger = SlowCharger::default();
        // A good charger starts low, then agrees on more.
        assert_eq!(charger.update(start, Some(2.5)), None);
        assert_eq!(charger.update(after(2), Some(60.0)), None);
        assert_eq!(charger.update(after(8), Some(60.0)), None);
        // A weak one stays low.
        assert_eq!(charger.update(after(10), Some(2.5)), None);
        assert_eq!(charger.update(after(12), Some(7.5)), None);
        assert_eq!(charger.update(after(14), Some(7.5)), Some(7.5));
        // Unplugged, it starts again.
        assert_eq!(charger.update(after(16), None), None);
        assert_eq!(charger.update(after(18), Some(7.5)), None);
        // 10 W is enough.
        assert_eq!(charger.update(after(20), Some(10.0)), None);
        assert_eq!(charger.update(after(30), Some(10.0)), None);
    }

    #[test]
    fn times_are_short() {
        assert_eq!(short(0.4), "25m");
        assert_eq!(short(4.0), "4h 00m");
        assert_eq!(short(27.8), "27h 50m");
    }

    #[test]
    fn a_charger_change_or_sleep_uses_the_momentary_rate_for_a_minute() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        // The battery's own average says 20 hours throughout.
        let draining = battery(State::Discharging, Some(20.0));
        let not_read = || -> Option<f64> { panic!("the average is valid") };
        let mut estimate = Estimate::default();

        // Already on battery when the desktop starts: the average is valid.
        assert!(!estimate.restarts(start, State::Discharging, false));
        assert_eq!(estimate.hours_left(start, &draining, not_read), Some(20.0));

        let charging = battery(State::Charging, None);
        // Plugged in: 30 Wh to go at 20 W.
        assert!(estimate.restarts(after(10), State::Charging, false));
        assert_eq!(
            estimate.hours_left(after(10), &charging, || Some(20.0)),
            Some(1.5)
        );

        // Unplugged: 30 Wh at 5 W, then at the mean of 5 W and 10 W.
        assert!(estimate.restarts(after(20), State::Discharging, false));
        assert_eq!(
            estimate.hours_left(after(20), &draining, || Some(5.0)),
            Some(6.0)
        );
        assert!(!estimate.restarts(after(22), State::Discharging, false));
        assert_eq!(
            estimate.hours_left(after(22), &draining, || Some(10.0)),
            Some(4.0)
        );
        assert_eq!(
            estimate.hours_left(after(80), &draining, not_read),
            Some(20.0)
        );

        // Sleep starts again, and an unreadable draw gives no estimate.
        assert!(estimate.restarts(after(90), State::Discharging, true));
        assert_eq!(estimate.hours_left(after(90), &draining, || None), None);
    }
}
