//! `tillyos-settings power watch`: the battery and power mode, for a
//! desktop's battery indicator.
//!
//! Prints one line of tab-separated `key=value` fields at the start and
//! whenever one changes, until its standard input closes (the desktop that
//! started it has gone). One waiting process costs less than starting this
//! program for every reading. It sleeps between readings: ten seconds on
//! battery, longer when plugged in, and it wakes at once when UPower reports
//! a charger change or the power mode changes.
//!
//! - `state`: `discharging`, `charging`, `full`, `holding`, `unknown`, or
//!   `none` without a battery;
//! - `percent`: the charge, if known;
//! - `time`: the time left, such as `4h 25m`, if it can be estimated;
//! - `mode`: the chosen mode, and `profile`, the one in force. Both are left
//!   out on a computer without power modes.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use super::battery::{State, Summary, hours_minutes};
use super::{Current, Profile};

const ON_BATTERY: Duration = Duration::from_secs(10);
/// Plugged in, only the charge changes, slowly.
const PLUGGED_IN: Duration = Duration::from_secs(60);
/// sysfs can lag UPower's charger signal: read again soon after one.
const RECHECK: Duration = Duration::from_secs(3);
const RECHECKS: u8 = 3;
/// The battery reports its current averaged over a minute. Until that minute
/// has passed, the average still includes charging or sleep.
const SETTLE: Duration = Duration::from_secs(60);

/// Whether the average current describes the computer's use now.
#[derive(Default)]
struct Settling {
    state: Option<State>,
    until: Option<Instant>,
}

impl Settling {
    fn settled(&mut self, now: Instant, state: State, slept: bool) -> bool {
        let unplugged = state == State::Discharging
            && self
                .state
                .is_some_and(|before| before != State::Discharging);
        if unplugged || slept {
            self.until = Some(now + SETTLE);
        }
        self.state = Some(state);
        self.until.is_none_or(|until| now >= until)
    }
}

/// `4h 25m`, or `25m` under an hour.
fn short(hours: f64) -> String {
    match hours_minutes(hours) {
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m:02}m"),
    }
}

fn line(battery: Option<&Summary>, settled: bool, mode: Option<(bool, Profile)>) -> String {
    let mut line = String::from("state=");
    line.push_str(match battery.map(|battery| battery.state) {
        None => "none",
        Some(State::Discharging) => "discharging",
        Some(State::Charging) => "charging",
        Some(State::Full) => "full",
        Some(State::Holding) => "holding",
        Some(State::Unknown) => "unknown",
    });
    if let Some(percent) = battery.and_then(|battery| battery.percent) {
        let _ = write!(line, "\tpercent={percent}");
    }
    if let Some(hours) = battery
        .and_then(|battery| battery.hours_left)
        .filter(|_| settled)
    {
        let _ = write!(line, "\ttime={}", short(hours));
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
    let mut settling = Settling::default();
    let mut printed = String::new();
    let mut battery = None;
    let mut settled = true;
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
                .is_ok_and(|passed| passed > now.duration_since(last.0) + RECHECK);
            last = (now, wall);
            battery = Summary::read_charge(root);
            let state = battery.as_ref().map_or(State::Unknown, |b| b.state);
            settled = settling.settled(now, state, slept);
            due = now
                + if rechecks > 0 {
                    rechecks -= 1;
                    RECHECK
                } else if state == State::Discharging {
                    ON_BATTERY
                } else {
                    PLUGGED_IN
                };
        }
        let mode = modes.then(|| {
            let Current {
                automatic, profile, ..
            } = super::current();
            (automatic, profile)
        });
        let next = line(battery.as_ref(), settled, mode);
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
        }
    }

    #[test]
    fn lines_name_the_time_and_the_chosen_and_active_modes() {
        let draining = battery(State::Discharging, Some(4.41));
        assert_eq!(
            line(Some(&draining), true, Some((true, Profile::Balanced))),
            "state=discharging\tpercent=69\ttime=4h 25m\tmode=automatic\tprofile=balanced"
        );
        assert_eq!(
            line(Some(&draining), false, Some((false, Profile::Extreme))),
            "state=discharging\tpercent=69\tmode=extreme\tprofile=extreme"
        );
        assert_eq!(
            line(Some(&battery(State::Full, None)), true, None),
            "state=full\tpercent=69"
        );
        assert_eq!(line(None, true, None), "state=none");
    }

    #[test]
    fn times_are_short() {
        assert_eq!(short(0.4), "25m");
        assert_eq!(short(4.0), "4h 00m");
        assert_eq!(short(27.8), "27h 50m");
    }

    #[test]
    fn the_estimate_waits_a_minute_after_unplugging_or_sleep() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        // Already on battery when the desktop starts: nothing to wait for.
        let mut settling = Settling::default();
        assert!(settling.settled(start, State::Discharging, false));
        assert!(settling.settled(after(10), State::Charging, false));
        assert!(!settling.settled(after(20), State::Discharging, false));
        assert!(!settling.settled(after(70), State::Discharging, false));
        assert!(settling.settled(after(80), State::Discharging, false));
        assert!(!settling.settled(after(90), State::Discharging, true));
        assert!(settling.settled(after(150), State::Discharging, false));
    }
}
