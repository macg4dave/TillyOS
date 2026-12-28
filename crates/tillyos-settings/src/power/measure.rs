//! `tillyos-settings power measure`: what the machine draws, and why.
//!
//! Samples the battery's power once per interval and reads the kernel's
//! counters at the start and end of the window: time at each CPU frequency,
//! idle-state residency, interrupts and context switches, CPU use,
//! temperatures and GPU frequency. A fixed CPU workload can run at the
//! start of the window; with the window length fixed, the energy for the
//! whole window compares "finish fast, then idle" against "run slowly"
//! fairly. Runs as any user; reads only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tillyos::error::{Error, Result};
use tillyos::fsutil;

use super::caps::Capabilities;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) seconds: u64,
    pub(crate) interval: Duration,
    pub(crate) label: String,
    /// Threads and millions of rounds per thread.
    pub(crate) work: Option<(usize, u64)>,
    /// Wait until every temperature sensor is at or below this many °C
    /// before the window starts.
    pub(crate) start_below: Option<u64>,
    pub(crate) json: bool,
}

/// How long `--start-below` waits for the machine to cool.
const COOL_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const COOL_POLL: Duration = Duration::from_secs(5);

impl Options {
    pub(crate) fn parse(args: &[String]) -> Result<Self> {
        let mut options = Options {
            seconds: 60,
            interval: Duration::from_secs(1),
            label: String::new(),
            work: None,
            start_below: None,
            json: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| Error::invalid(format!("{arg} needs a value")))
            };
            match arg.as_str() {
                "--seconds" => options.seconds = number(value()?, 5, 86_400)?,
                "--interval-ms" => {
                    options.interval = Duration::from_millis(number(value()?, 100, 60_000)?);
                }
                "--label" => options.label = value()?.clone(),
                "--work" => {
                    let text = value()?;
                    let (threads, rounds) = text
                        .split_once(':')
                        .ok_or_else(|| Error::invalid("--work THREADS:MILLIONS"))?;
                    let threads = usize::try_from(number(threads, 1, 64)?)
                        .map_err(|_| Error::invalid("too many threads"))?;
                    options.work = Some((threads, number(rounds, 1, 1_000_000)?));
                }
                "--start-below" => options.start_below = Some(number(value()?, 30, 90)?),
                "--json" => options.json = true,
                other => return Err(Error::invalid(format!("unknown option {other}"))),
            }
        }
        Ok(options)
    }
}

fn number(text: &str, min: u64, max: u64) -> Result<u64> {
    text.parse::<u64>()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| Error::invalid(format!("{text:?}: expected {min}–{max}")))
}

/// The measurement, as printed.
#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct Report {
    pub(crate) label: String,
    pub(crate) profile: String,
    pub(crate) seconds: f64,
    pub(crate) on_battery: bool,
    pub(crate) samples: usize,
    pub(crate) watts_mean: Option<f64>,
    pub(crate) watts_sd: Option<f64>,
    pub(crate) watt_hours: Option<f64>,
    pub(crate) battery_percent: Option<u32>,
    pub(crate) runtime_hours_remaining: Option<f64>,
    pub(crate) runtime_hours_full: Option<f64>,
    pub(crate) brightness: Option<String>,
    pub(crate) brightness_changed: bool,
    pub(crate) profile_changed: bool,
    /// Why this window should not be compared with others: the charger,
    /// brightness or profile changed. Empty when it can be compared.
    pub(crate) discard: Vec<String>,
    pub(crate) core_busy_percent: BTreeMap<u32, f64>,
    pub(crate) work_seconds: Option<f64>,
    pub(crate) cpu_busy_percent: BTreeMap<String, f64>,
    pub(crate) cpu_mean_mhz: BTreeMap<String, f64>,
    /// Per policy: idle state name → share of the window.
    pub(crate) idle_residency_percent: BTreeMap<String, BTreeMap<String, f64>>,
    pub(crate) interrupts_per_second: f64,
    pub(crate) numbered_irqs_per_second: BTreeMap<u32, f64>,
    pub(crate) pressure_some_percent: BTreeMap<String, f64>,
    pub(crate) mmc_io_bytes: BTreeMap<String, [u64; 2]>,
    pub(crate) context_switches_per_second: f64,
    pub(crate) gpu_mean_mhz: Option<f64>,
    pub(crate) temperature_start_c: Option<f64>,
    pub(crate) temperature_max_c: Option<f64>,
    pub(crate) temperature_mean_c: Option<f64>,
    /// Per CPU policy: the frequency limit at the start and the lowest seen,
    /// in MHz. A lower second value means thermal throttling or a profile
    /// change capped the CPUs during the window.
    pub(crate) cpu_limit_mhz: BTreeMap<String, [f64; 2]>,
    /// The GPU's frequency limit at the start and the lowest seen, in MHz.
    pub(crate) gpu_limit_mhz: Option<[f64; 2]>,
}

/// The counters read at each end of the window.
#[derive(Debug, Clone, Default)]
struct Counters {
    /// Per CPU: (busy, total) jiffies.
    cpu: BTreeMap<u32, (u64, u64)>,
    interrupts: u64,
    irqs: BTreeMap<u32, u64>,
    pressure_us: BTreeMap<String, u64>,
    mmc_sectors: BTreeMap<String, [u64; 2]>,
    context_switches: u64,
    /// Per policy: frequency (kHz) → time (10 ms units).
    time_in_state: BTreeMap<String, BTreeMap<u64, u64>>,
    /// Per CPU: state name → residency (µs).
    idle: BTreeMap<u32, BTreeMap<String, u64>>,
}

impl Counters {
    fn read(root: &Path, caps: &Capabilities) -> Self {
        let mut counters = Counters::default();
        for resource in ["cpu", "memory", "io"] {
            if let Some(total) =
                read_trim(&root.join("proc/pressure").join(resource)).and_then(|s| some_us(&s))
            {
                counters.pressure_us.insert(resource.into(), total);
            }
        }
        if let Some(text) = read_trim(&root.join("proc/interrupts")) {
            counters.irqs = numbered_irqs(&text);
        }
        if let Some(text) = read_trim(&root.join("proc/diskstats")) {
            counters.mmc_sectors = text.lines().filter_map(mmc_sectors).collect();
        }
        if let Ok(stat) = fsutil::read_text(&root.join("proc/stat")) {
            parse_stat(&stat, &mut counters);
        }
        for policy in &caps.policies {
            let path = policy.dir.join("stats/time_in_state");
            if let Ok(text) = fsutil::read_text(&path) {
                let table = text
                    .lines()
                    .filter_map(|line| {
                        let mut parts = line.split_whitespace();
                        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
                    })
                    .collect();
                counters.time_in_state.insert(policy.name.clone(), table);
            }
        }
        for &cpu in &caps.cpus {
            let dir = root.join(format!("sys/devices/system/cpu/cpu{cpu}/cpuidle"));
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut states = BTreeMap::new();
            for entry in entries.filter_map(|e| e.ok()) {
                let path = entry.path();
                let name = fsutil::read_text(&path.join("name")).unwrap_or_default();
                let time = fsutil::read_text(&path.join("time"))
                    .ok()
                    .and_then(|t| t.trim().parse().ok());
                if let (false, Some(time)) = (name.trim().is_empty(), time) {
                    states.insert(name.trim().to_owned(), time);
                }
            }
            counters.idle.insert(cpu, states);
        }
        counters
    }
}

fn some_us(text: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        line.strip_prefix("some ")?
            .split_whitespace()
            .find_map(|field| field.strip_prefix("total=")?.parse().ok())
    })
}

// Exclude architecture-specific summary rows such as IPI and Err.
fn numbered_irqs(text: &str) -> BTreeMap<u32, u64> {
    let mut lines = text.lines();
    let mut totals = BTreeMap::new();
    for name in lines.next().unwrap_or_default().split_whitespace() {
        let Some(cpu) = name.strip_prefix("CPU").and_then(|s| s.parse::<u32>().ok()) else {
            return BTreeMap::new();
        };
        totals.insert(cpu, 0u64);
    }
    let mut seen = false;
    for line in lines {
        let mut fields = line.split_whitespace();
        if fields
            .next()
            .and_then(|s| s.strip_suffix(':')?.parse::<u32>().ok())
            .is_none()
        {
            continue;
        }
        for total in totals.values_mut() {
            let Some(count) = fields.next().and_then(|s| s.parse::<u64>().ok()) else {
                return BTreeMap::new();
            };
            *total = total.saturating_add(count);
        }
        seen = true;
    }
    if seen { totals } else { BTreeMap::new() }
}

// Whole MMC disks only. Partitions would count the same requests twice.
fn mmc_sectors(line: &str) -> Option<(String, [u64; 2])> {
    let mut fields = line.split_whitespace();
    let name = fields.nth(2)?;
    name.strip_prefix("mmcblk")?.parse::<u32>().ok()?;
    let read = fields.nth(2)?.parse().ok()?;
    let written = fields.nth(3)?.parse().ok()?;
    Some((name.into(), [read, written]))
}

fn parse_stat(stat: &str, counters: &mut Counters) {
    for line in stat.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let numbers: Vec<u64> = parts.filter_map(|p| p.parse().ok()).collect();
        if let Some(cpu) = key.strip_prefix("cpu").and_then(|n| n.parse::<u32>().ok()) {
            // user nice system idle iowait irq softirq steal
            let total: u64 = numbers.iter().take(8).sum();
            let idle = numbers.get(3).copied().unwrap_or(0) + numbers.get(4).copied().unwrap_or(0);
            counters
                .cpu
                .insert(cpu, (total.saturating_sub(idle), total));
        } else if key == "intr" {
            counters.interrupts = numbers.first().copied().unwrap_or(0);
        } else if key == "ctxt" {
            counters.context_switches = numbers.first().copied().unwrap_or(0);
        }
    }
}

/// The battery: the first power supply of type Battery that powers the
/// system (not a mouse's).
pub(super) struct Battery {
    dir: PathBuf,
    chargers: Vec<PathBuf>,
}

impl Battery {
    pub(super) fn find(root: &Path) -> Option<Self> {
        let dir = root.join("sys/class/power_supply");
        let mut battery = None;
        let mut chargers = Vec::new();
        for entry in std::fs::read_dir(&dir).ok()?.filter_map(|e| e.ok()) {
            let path = entry.path();
            let kind = read_trim(&path.join("type")).unwrap_or_default();
            if kind == "Battery"
                && battery.is_none()
                && read_trim(&path.join("scope")).as_deref() != Some("Device")
            {
                battery = Some(path);
            } else if kind != "Battery" && path.join("online").is_file() {
                chargers.push(path);
            }
        }
        battery.map(|dir| Battery { dir, chargers })
    }

    fn number(&self, name: &str) -> Option<f64> {
        read_trim(&self.dir.join(name))?.parse::<f64>().ok()
    }

    pub(super) fn supply(&self) -> (bool, Option<u8>) {
        let on_battery = read_trim(&self.dir.join("status")).as_deref() == Some("Discharging")
            && !self
                .chargers
                .iter()
                .any(|c| read_trim(&c.join("online")).as_deref() == Some("1"));
        (on_battery, self.capacity())
    }

    pub(super) fn capacity(&self) -> Option<u8> {
        read_trim(&self.dir.join("capacity"))?
            .parse()
            .ok()
            .filter(|n| *n <= 100)
    }

    /// Watts drawn now.
    pub(super) fn watts(&self) -> Option<f64> {
        if let Some(micro) = self.number("power_now") {
            return Some(micro.abs() / 1e6);
        }
        Some(self.number("voltage_now")? / 1e6 * self.number("current_now")?.abs() / 1e6)
    }

    /// Watts drawn on average, as the fuel gauge reports it; the momentary
    /// draw where there is no average.
    pub(super) fn average_watts(&self) -> Option<f64> {
        if let Some(micro) = self.number("power_avg") {
            return Some(micro.abs() / 1e6);
        }
        match (self.number("voltage_now"), self.number("current_avg")) {
            (Some(volts), Some(amps)) => Some(volts / 1e6 * amps.abs() / 1e6),
            _ => self.watts(),
        }
    }

    /// The full charge as a share of the design capacity, in percent.
    pub(super) fn health(&self) -> Option<u8> {
        let ratio = match (
            self.number("energy_full"),
            self.number("energy_full_design"),
        ) {
            (Some(full), Some(design)) => full / design,
            _ => self.number("charge_full")? / self.number("charge_full_design")?,
        };
        // A new battery can hold a little more than its design capacity.
        let percent = (ratio * 100.0).round();
        if !(1.0..=150.0).contains(&percent) {
            return None;
        }
        // Within 1..=150, so it fits.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let percent = percent as u8;
        Some(percent)
    }

    pub(super) fn cycles(&self) -> Option<u32> {
        read_trim(&self.dir.join("cycle_count"))?.parse().ok()
    }

    pub(super) fn status(&self) -> Option<String> {
        read_trim(&self.dir.join("status"))
    }

    pub(super) fn chargers_offline(&self) -> bool {
        self.chargers
            .iter()
            .all(|c| read_trim(&c.join("online")).as_deref() == Some("0"))
    }

    /// The most watts the connected chargers can supply, by the voltage and
    /// current agreed with each. None if unplugged or if one does not say.
    pub(super) fn charger_watts(&self) -> Option<f64> {
        let mut total = None;
        for charger in &self.chargers {
            if read_trim(&charger.join("online")).as_deref() != Some("1") {
                continue;
            }
            let number = |name: &str| {
                read_trim(&charger.join(name))?
                    .parse::<f64>()
                    .ok()
                    .filter(|n| *n > 0.0)
            };
            // Not `voltage_now`, which sags under load.
            let watts = number("voltage_max_design")? / 1e6 * number("current_max")? / 1e6;
            total = Some(total.unwrap_or(0.0) + watts);
        }
        total
    }

    /// The kernel's charge limit (`charge_control_end_threshold`), if the
    /// driver has one.
    pub(super) fn end_threshold(&self) -> Option<u8> {
        read_trim(&self.dir.join("charge_control_end_threshold"))?
            .parse()
            .ok()
            .filter(|n| *n <= 100)
    }

    pub(super) fn remaining_wh(&self) -> Option<f64> {
        self.number("energy_now")
            .map(|e| e / 1e6)
            .or_else(|| Some(self.number("charge_now")? / 1e6 * self.number("voltage_now")? / 1e6))
    }

    /// Watt-hours left and when full.
    pub(super) fn energy(&self) -> (Option<f64>, Option<f64>) {
        let now = self.remaining_wh();
        let full = self.number("energy_full").map(|e| e / 1e6).or_else(|| {
            let voltage = self
                .number("voltage_min_design")
                .or_else(|| self.number("voltage_now"))?;
            Some(self.number("charge_full")? / 1e6 * voltage / 1e6)
        });
        (now, full)
    }

    fn discharging(&self) -> bool {
        self.status().as_deref() == Some("Discharging") && self.chargers_offline()
    }
}

fn read_trim(path: &Path) -> Option<String> {
    fsutil::read_text(path).ok().map(|t| t.trim().to_owned())
}

fn thermal_zones(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root.join("sys/class/thermal")) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.path().join("temp"))
        .filter(|p| p.is_file() && p.to_string_lossy().contains("thermal_zone"))
        .collect()
}

/// A fixed amount of integer work on `threads` threads, so profiles can be
/// compared on the energy to finish the same task.
fn work(threads: usize, millions: u64) -> thread::JoinHandle<Duration> {
    thread::spawn(move || {
        let started = Instant::now();
        let workers: Vec<_> = (0..threads)
            .map(|seed| {
                thread::spawn(move || {
                    let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ seed as u64;
                    for _ in 0..millions * 1_000_000 {
                        // xorshift64*
                        x ^= x >> 12;
                        x ^= x << 25;
                        x ^= x >> 27;
                        x = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
                    }
                    std::hint::black_box(x)
                })
            })
            .collect();
        for worker in workers {
            let _ = worker.join();
        }
        started.elapsed()
    })
}

pub(crate) fn run(options: &Options) -> Result<String> {
    let root = Path::new("/");
    let caps = Capabilities::discover(root);
    let battery = Battery::find(root);
    let zones = thermal_zones(root);
    if let Some(limit) = options.start_below {
        wait_until_cool(&zones, limit as f64)?;
    }
    let gpu_freq = caps.gpu.as_ref().map(|gpu| gpu.dir.join("cur_freq"));
    let gpu_limit = caps.gpu.as_ref().map(|gpu| gpu.dir.join("max_freq"));
    let cpu_limits: Vec<(String, PathBuf)> = caps
        .policies
        .iter()
        .map(|p| {
            (
                super::plan::cpu_range(&p.cpus),
                p.dir.join("scaling_max_freq"),
            )
        })
        .collect();
    let profile = || super::current().profile.as_str();

    let brightness = || {
        caps.backlight.as_ref().and_then(|b| {
            Some(format!(
                "{}/{}",
                read_trim(&b.dir.join("brightness"))?,
                b.max
            ))
        })
    };
    let mut report = Report {
        label: options.label.clone(),
        profile: profile().to_owned(),
        brightness: brightness(),
        temperature_start_c: zone_temperatures(&zones).into_iter().reduce(f64::max),
        on_battery: battery.as_ref().is_some_and(Battery::discharging),
        ..Report::default()
    };
    if let Some(battery) = &battery {
        report.battery_percent =
            read_trim(&battery.dir.join("capacity")).and_then(|c| c.parse().ok());
    }

    let start = Counters::read(root, &caps);
    let started = Instant::now();
    let workload = options
        .work
        .map(|(threads, millions)| work(threads, millions));
    let window = Duration::from_secs(options.seconds);
    let (mut watts, mut temps, mut gpu) = (Vec::new(), Vec::new(), Vec::new());
    let mut temp_max: Option<f64> = None;
    let mut next = started;
    while started.elapsed() < window {
        report.observe(
            battery.as_ref().is_some_and(Battery::discharging),
            brightness(),
            profile(),
        );
        if let Some(w) = battery.as_ref().and_then(Battery::watts) {
            watts.push(w);
        }
        for c in zone_temperatures(&zones) {
            temps.push(c);
            temp_max = Some(temp_max.map_or(c, |m: f64| m.max(c)));
        }
        if let Some(freq) = gpu_freq.as_ref().and_then(|p| mhz(p, 1e6)) {
            gpu.push(freq);
        }
        for (cpus, path) in &cpu_limits {
            if let Some(limit) = mhz(path, 1e3) {
                lowest(
                    report
                        .cpu_limit_mhz
                        .entry(cpus.clone())
                        .or_insert([limit; 2]),
                    limit,
                );
            }
        }
        if let Some(limit) = gpu_limit.as_ref().and_then(|p| mhz(p, 1e6)) {
            lowest(report.gpu_limit_mhz.get_or_insert([limit; 2]), limit);
        }
        next += options.interval;
        thread::sleep(
            next.min(started + window)
                .saturating_duration_since(Instant::now()),
        );
    }
    let elapsed = started.elapsed().as_secs_f64();
    report.observe(
        battery.as_ref().is_some_and(Battery::discharging),
        brightness(),
        profile(),
    );
    report.discard = report.discard_reasons();
    let end = Counters::read(root, &caps);
    if let Some(handle) = workload {
        // Report the time even when the work outlasted the window.
        report.work_seconds = handle.join().ok().map(|d| d.as_secs_f64());
    }

    report.seconds = elapsed;
    report.samples = watts.len();
    if report.on_battery && !watts.is_empty() {
        let (mean, sd) = mean_sd(&watts);
        report.watts_mean = Some(mean);
        report.watts_sd = Some(sd);
        report.watt_hours = Some(mean * elapsed / 3600.0);
        if let Some(battery) = battery.filter(|_| mean > 0.0) {
            let (now, full) = battery.energy();
            report.runtime_hours_remaining = now.map(|wh| wh / mean);
            report.runtime_hours_full = full.map(|wh| wh / mean);
        }
    }
    if !temps.is_empty() {
        report.temperature_mean_c = Some(mean_sd(&temps).0);
        report.temperature_max_c = temp_max;
    }
    if !gpu.is_empty() {
        report.gpu_mean_mhz = Some(mean_sd(&gpu).0);
    }
    summarize(&caps, &start, &end, elapsed, &mut report);

    if options.json {
        serde_json::to_string_pretty(&report)
            .map(|text| text + "\n")
            .map_err(|e| Error::invalid(e.to_string()))
    } else {
        Ok(text(&report))
    }
}

impl Report {
    fn observe(&mut self, discharging: bool, brightness: Option<String>, profile: &str) {
        self.on_battery &= discharging;
        self.brightness_changed |= self.brightness != brightness;
        self.profile_changed |= self.profile != profile;
    }

    fn discard_reasons(&self) -> Vec<String> {
        [
            (!self.on_battery, "not discharging on battery throughout"),
            (self.brightness_changed, "brightness changed"),
            (self.profile_changed, "power profile changed"),
        ]
        .into_iter()
        .filter(|(hit, _)| *hit)
        .map(|(_, why)| why.to_owned())
        .collect()
    }

    /// The CPU policies, and the GPU, whose limit fell during the window.
    fn limited(&self) -> Vec<String> {
        let fell = |[start, low]: [f64; 2]| low < start;
        let mut out: Vec<String> = self
            .cpu_limit_mhz
            .iter()
            .filter(|(_, range)| fell(**range))
            .map(|(cpus, [start, low])| format!("CPUs {cpus} {start:.0}→{low:.0} MHz"))
            .collect();
        if let Some([start, low]) = self.gpu_limit_mhz.filter(|r| fell(*r)) {
            out.push(format!("GPU {start:.0}→{low:.0} MHz"));
        }
        out
    }
}

/// Wait until the hottest sensor is at or below `limit` °C, so windows
/// start from comparable temperatures. Gives up after [`COOL_TIMEOUT`].
fn wait_until_cool(zones: &[PathBuf], limit: f64) -> Result<()> {
    let started = Instant::now();
    let mut told = false;
    loop {
        let Some(hottest) = zone_temperatures(zones).into_iter().reduce(f64::max) else {
            return Err(Error::invalid("--start-below: no temperature sensors"));
        };
        if hottest <= limit {
            return Ok(());
        }
        if started.elapsed() >= COOL_TIMEOUT {
            return Err(Error::invalid(format!(
                "--start-below: still {hottest:.1} °C after {} minutes",
                COOL_TIMEOUT.as_secs() / 60
            )));
        }
        if !told {
            eprintln!("Waiting for the hottest sensor ({hottest:.1} °C) to reach {limit:.0} °C…");
            told = true;
        }
        thread::sleep(COOL_POLL);
    }
}

fn zone_temperatures(zones: &[PathBuf]) -> Vec<f64> {
    zones
        .iter()
        .filter_map(|zone| read_trim(zone)?.parse::<f64>().ok())
        .map(|t| t / 1000.0)
        .collect()
}

/// A frequency file's value in MHz, given the file's units per MHz.
fn mhz(path: &Path, per_mhz: f64) -> Option<f64> {
    read_trim(path)?.parse::<f64>().ok().map(|v| v / per_mhz)
}

fn lowest(range: &mut [f64; 2], value: f64) {
    range[1] = range[1].min(value);
}

fn summarize(
    caps: &Capabilities,
    start: &Counters,
    end: &Counters,
    elapsed: f64,
    report: &mut Report,
) {
    for (cpu, a) in &start.cpu {
        if let Some(b) = end.cpu.get(cpu) {
            let ticks = b.1.saturating_sub(a.1);
            if ticks > 0 {
                report
                    .core_busy_percent
                    .insert(*cpu, 100.0 * b.0.saturating_sub(a.0) as f64 / ticks as f64);
            }
        }
    }
    for policy in &caps.policies {
        let cpus = super::plan::cpu_range(&policy.cpus);
        let (mut busy, mut total) = (0u64, 0u64);
        for cpu in &policy.cpus {
            if let (Some(a), Some(b)) = (start.cpu.get(cpu), end.cpu.get(cpu)) {
                busy += b.0.saturating_sub(a.0);
                total += b.1.saturating_sub(a.1);
            }
        }
        if total > 0 {
            report
                .cpu_busy_percent
                .insert(cpus.clone(), 100.0 * busy as f64 / total as f64);
        }
        if let (Some(a), Some(b)) = (
            start.time_in_state.get(&policy.name),
            end.time_in_state.get(&policy.name),
        ) {
            let deltas: Vec<(u64, u64)> = b
                .iter()
                .map(|(freq, time)| {
                    (
                        *freq,
                        time.saturating_sub(a.get(freq).copied().unwrap_or(0)),
                    )
                })
                .collect();
            let time: u64 = deltas.iter().map(|(_, t)| t).sum();
            if time > 0 {
                let weighted: f64 = deltas.iter().map(|(f, t)| *f as f64 * *t as f64).sum();
                report
                    .cpu_mean_mhz
                    .insert(cpus.clone(), weighted / time as f64 / 1000.0);
            }
        }
        let mut idle: BTreeMap<String, f64> = BTreeMap::new();
        for cpu in &policy.cpus {
            if let (Some(a), Some(b)) = (start.idle.get(cpu), end.idle.get(cpu)) {
                for (state, time) in b {
                    let delta = time.saturating_sub(a.get(state).copied().unwrap_or(0));
                    *idle.entry(state.clone()).or_default() += delta as f64;
                }
            }
        }
        let window_us = elapsed * 1e6 * policy.cpus.len() as f64;
        if window_us > 0.0 && !idle.is_empty() {
            for value in idle.values_mut() {
                *value = 100.0 * *value / window_us;
            }
            report.idle_residency_percent.insert(cpus, idle);
        }
    }
    if elapsed > 0.0 {
        for (cpu, count) in &end.irqs {
            if let Some(delta) = start.irqs.get(cpu).and_then(|a| count.checked_sub(*a)) {
                report
                    .numbered_irqs_per_second
                    .insert(*cpu, delta as f64 / elapsed);
            }
        }
        for (resource, us) in &end.pressure_us {
            if let Some(delta) = start
                .pressure_us
                .get(resource)
                .and_then(|a| us.checked_sub(*a))
            {
                report
                    .pressure_some_percent
                    .insert(resource.clone(), delta as f64 / (elapsed * 10_000.0));
            }
        }
        for (name, [read, written]) in &end.mmc_sectors {
            if let Some([r, w]) = start.mmc_sectors.get(name) {
                let bytes = |n: u64, old| n.checked_sub(old)?.checked_mul(512);
                if let (Some(rx), Some(tx)) = (bytes(*read, *r), bytes(*written, *w)) {
                    report.mmc_io_bytes.insert(name.clone(), [rx, tx]);
                }
            }
        }
        report.interrupts_per_second =
            end.interrupts.saturating_sub(start.interrupts) as f64 / elapsed;
        report.context_switches_per_second =
            end.context_switches.saturating_sub(start.context_switches) as f64 / elapsed;
    }
}

fn mean_sd(values: &[f64]) -> (f64, f64) {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    (mean, variance.sqrt())
}

fn text(report: &Report) -> String {
    let mut out = String::new();
    let opt = |v: Option<f64>, digits: usize| {
        v.map(|v| format!("{v:.digits$}"))
            .unwrap_or_else(|| "n/a".into())
    };
    out.push_str(&format!(
        "{}profile {}, {:.0} s, {} samples, {}\n",
        if report.label.is_empty() {
            String::new()
        } else {
            format!("{}: ", report.label)
        },
        report.profile,
        report.seconds,
        report.samples,
        if report.on_battery {
            "on battery"
        } else {
            "continuous battery discharge unconfirmed, power estimates omitted"
        }
    ));
    out.push_str(&format!(
        "power {} W (sd {}), energy {} Wh, runtime {} h at this draw ({} h from full)\n",
        opt(report.watts_mean, 3),
        opt(report.watts_sd, 3),
        opt(report.watt_hours, 4),
        opt(report.runtime_hours_remaining, 1),
        opt(report.runtime_hours_full, 1),
    ));
    if !report.discard.is_empty() {
        out.push_str(&format!(
            "Not comparable: {}. Repeat the window.\n",
            report.discard.join(", ")
        ));
    }
    let limited = report.limited();
    if !limited.is_empty() {
        out.push_str(&format!(
            "Frequency limit fell during the window (thermal or profile): {}\n",
            limited.join(", ")
        ));
    }
    if let Some(seconds) = report.work_seconds {
        out.push_str(&format!("workload finished in {seconds:.2} s\n"));
    }
    out.push_str(&format!(
        "brightness {}, battery {}%\n",
        report.brightness.as_deref().unwrap_or("n/a"),
        report
            .battery_percent
            .map(|p| p.to_string())
            .unwrap_or_else(|| "n/a".into())
    ));
    for (cpus, busy) in &report.cpu_busy_percent {
        out.push_str(&format!(
            "CPUs {cpus}: busy {busy:.1}%, mean {} MHz",
            opt(report.cpu_mean_mhz.get(cpus).copied(), 0)
        ));
        if let Some(idle) = report.idle_residency_percent.get(cpus) {
            let states: Vec<String> = idle.iter().map(|(s, p)| format!("{s} {p:.1}%")).collect();
            out.push_str(&format!(", idle {}", states.join(", ")));
        }
        out.push('\n');
    }
    out.push_str(&format!(
        "interrupts {:.0}/s, context switches {:.0}/s, GPU mean {} MHz, temperature start {} °C, mean {} °C, max {} °C\n",
        report.interrupts_per_second,
        report.context_switches_per_second,
        opt(report.gpu_mean_mhz, 0),
        opt(report.temperature_start_c, 1),
        opt(report.temperature_mean_c, 1),
        opt(report.temperature_max_c, 1),
    ));
    for (resource, percent) in &report.pressure_some_percent {
        out.push_str(&format!("{resource} pressure (some) {percent:.2}%\n"));
    }
    for (name, [read, written]) in &report.mmc_io_bytes {
        out.push_str(&format!(
            "{name} read {read} bytes, wrote {written} bytes\n"
        ));
    }
    for (cpu, rate) in &report.numbered_irqs_per_second {
        out.push_str(&format!("CPU{cpu} numbered IRQs {rate:.1}/s\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn options_are_checked() -> Result<()> {
        let options = Options::parse(&args(
            "--seconds 120 --work 2:500 --label idle --start-below 45 --json",
        ))?;
        assert_eq!(options.seconds, 120);
        assert_eq!(options.work, Some((2, 500)));
        assert_eq!(options.start_below, Some(45));
        assert!(options.json);
        for bad in [
            "--seconds 1",
            "--start-below 20",
            "--start-below 95",
            "--work 2",
            "--work 0:5",
            "--bogus",
            "--seconds",
        ] {
            assert!(Options::parse(&args(bad)).is_err(), "{bad} accepted");
        }
        Ok(())
    }

    #[test]
    fn transient_changes_remain_visible() {
        let mut report = Report {
            on_battery: true,
            profile: "balanced".into(),
            brightness: Some("314/1023".into()),
            ..Report::default()
        };
        report.observe(true, Some("314/1023".into()), "balanced");
        assert!(report.on_battery && !report.brightness_changed && !report.profile_changed);
        assert!(report.discard_reasons().is_empty());
        report.observe(false, Some("577/1023".into()), "extreme");
        report.observe(true, Some("314/1023".into()), "balanced");
        assert!(!report.on_battery && report.brightness_changed && report.profile_changed);
        assert_eq!(
            report.discard_reasons(),
            [
                "not discharging on battery throughout",
                "brightness changed",
                "power profile changed"
            ]
        );
    }

    #[test]
    fn falling_limits_are_reported() {
        let mut range = [2050.0; 2];
        lowest(&mut range, 1923.0);
        lowest(&mut range, 2050.0);
        assert_eq!(range, [2050.0, 1923.0]);
        let report = Report {
            cpu_limit_mhz: BTreeMap::from([
                ("0–5".into(), [2000.0, 2000.0]),
                ("6–7".into(), range),
            ]),
            gpu_limit_mhz: Some([1000.0, 1000.0]),
            ..Report::default()
        };
        assert_eq!(report.limited(), ["CPUs 6–7 2050→1923 MHz"]);
    }

    #[test]
    fn counters_become_shares_of_the_window() {
        let mut start = Counters::default();
        let mut end = Counters::default();
        parse_stat(
            "cpu 1 2 3 4\ncpu0 100 0 0 900 0 0 0 0\ncpu1 0 0 0 1000 0 0 0 0\nintr 1000 5 6\nctxt 50\n",
            &mut start,
        );
        parse_stat(
            "cpu0 200 0 100 1600 100 0 0 0\ncpu1 0 0 0 2000 0 0 0 0\nintr 3000 5 6\nctxt 250\n",
            &mut end,
        );
        start.idle.insert(
            0,
            BTreeMap::from([("WFI".into(), 0), ("cpu-off".into(), 0)]),
        );
        end.idle.insert(
            0,
            BTreeMap::from([("WFI".into(), 500_000), ("cpu-off".into(), 1_000_000)]),
        );
        start.time_in_state.insert(
            "policy0".into(),
            BTreeMap::from([(500_000, 0), (2_000_000, 0)]),
        );
        end.time_in_state.insert(
            "policy0".into(),
            BTreeMap::from([(500_000, 300), (2_000_000, 100)]),
        );
        let caps = Capabilities {
            policies: vec![super::super::caps::CpuPolicy {
                dir: PathBuf::new(),
                name: "policy0".into(),
                cpus: vec![0, 1],
                min_khz: 500_000,
                max_khz: 2_000_000,
                available_khz: Vec::new(),
                rate_limit: None,
            }],
            ..Capabilities::default()
        };
        let mut report = Report::default();
        summarize(&caps, &start, &end, 2.0, &mut report);
        // cpu0: busy 200 of 1000 jiffies; cpu1 idle 1000 of 1000.
        assert_eq!(report.cpu_busy_percent.get("0–1").copied(), Some(10.0));
        assert_eq!(report.core_busy_percent.get(&0), Some(&20.0));
        assert_eq!(report.core_busy_percent.get(&1), Some(&0.0));
        // 3/4 of the time at 500 MHz, 1/4 at 2000 MHz.
        assert_eq!(report.cpu_mean_mhz.get("0–1").copied(), Some(875.0));
        // 1.5 s of off-state over 2 CPUs × 2 s.
        let idle = report.idle_residency_percent.get("0–1");
        assert_eq!(idle.and_then(|i| i.get("cpu-off")).copied(), Some(25.0));
        assert_eq!(report.interrupts_per_second, 1000.0);
        assert_eq!(report.context_switches_per_second, 100.0);
    }

    #[test]
    fn pressure_disk_and_irq_deltas() {
        assert_eq!(
            some_us("some avg10=4.21 total=200000\nfull total=22"),
            Some(200000)
        );
        assert_eq!(some_us("full total=22"), None);
        assert!(mmc_sectors("179 1 mmcblk0p1 1 2 3 4 5 6 7").is_none());
        assert!(numbered_irqs("CPU0 CPU1\n1: 9 GIC").is_empty());
        let mut start = Counters {
            irqs: numbered_irqs("CPU0 CPU6\n 1: 8 10 GIC\n 2: 0 0 GIC"),
            ..Counters::default()
        };
        let mut end = Counters {
            irqs: numbered_irqs("CPU0 CPU6\n 1: 10 8 GIC\n 2: 6 1 GIC\n IPI0: 9 9"),
            ..Counters::default()
        };
        start.pressure_us.insert("io".into(), 100000);
        end.pressure_us.insert("io".into(), 200000);
        end.pressure_us.insert("cpu".into(), 500000);
        start.mmc_sectors = mmc_sectors("179 0 mmcblk0 1 2 3 4 5 6 7 8")
            .into_iter()
            .collect();
        end.mmc_sectors = mmc_sectors("179 0 mmcblk0 2 2 5 4 6 6 10 8")
            .into_iter()
            .collect();
        let mut report = Report::default();
        summarize(&Capabilities::default(), &start, &end, 2.0, &mut report);
        assert_eq!(report.numbered_irqs_per_second, BTreeMap::from([(0, 4.0)]));
        assert_eq!(
            report.pressure_some_percent,
            BTreeMap::from([("io".into(), 5.0)])
        );
        assert_eq!(report.mmc_io_bytes.get("mmcblk0"), Some(&[1024, 1536]));
    }

    #[test]
    fn mean_and_spread() {
        assert_eq!(mean_sd(&[1.0, 3.0]), (2.0, 1.0));
    }
}
