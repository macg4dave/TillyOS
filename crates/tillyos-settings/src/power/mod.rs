//! Power profiles: Normal, Balanced and Extreme.
//!
//! The window asks the root helper to apply a profile
//! (`tillyos-settings power set <profile>`). systemd applies the saved
//! profile at boot (`power boot`) and after resume (`power restore`), and follows the
//! desktop's power menu, which talks to power-profiles-daemon, when its
//! state file changes (`power sync`). Only Automatic monitors demand.
//!
//! - [`caps`] reads what the hardware and kernel offer;
//! - [`config`] reads what each profile changes on this board;
//! - [`plan`] turns the two into writes;
//! - [`engine`] applies them as one reversible transaction;
//! - [`ppd`] keeps power-profiles-daemon in step;
//! - [`session`] makes the per-user changes (brightness, animations);
//! - [`measure`] records power use, for choosing the settings;
//! - [`battery`] reads the battery's health and UPower's charge limit;
//! - [`watch`] reports the battery and mode to a desktop's indicator.

pub(crate) mod automatic;
pub(crate) mod battery;
pub(crate) mod caps;
pub(crate) mod config;
#[cfg(target_os = "linux")]
pub(crate) mod critical;
mod defaults;
pub(crate) use defaults::Defaults;
pub(crate) mod engine;
pub(crate) mod measure;
pub(crate) mod plan;
pub(crate) mod ppd;
pub(crate) mod session;
#[cfg(any(target_os = "linux", test))]
pub(crate) mod watch;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, Result};
use tillyos::fsutil;

use crate::privileged::Change;
use caps::Capabilities;
use config::Config;
use engine::{Kernel, Outcome, Saved, Store, SystemKernel, Verdict};

/// Board files, named after a device-tree compatible string.
const BOARD_DIR: &str = "/usr/share/tillyos/power";
/// The administrator's changes, key by key.
const LOCAL_CONFIG: &str = "/etc/tillyos/power.conf";
/// Serializes transactions between the window, boot, resume and sync.
const LOCK: &str = "/run/tillyos-power.lock";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Profile {
    Normal,
    Balanced,
    Extreme,
}

impl Profile {
    pub(crate) const ALL: [Profile; 3] = [Profile::Normal, Profile::Balanced, Profile::Extreme];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Profile::Normal => "normal",
            Profile::Balanced => "balanced",
            Profile::Extreme => "extreme",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Profile::ALL.into_iter().find(|p| p.as_str() == text)
    }
}

/// Everything a transaction needs to know about this machine.
struct Context {
    root: PathBuf,
    caps: Capabilities,
    config: Config,
    /// A configuration file that could not be used.
    config_error: Option<String>,
    store: Store,
}

impl Context {
    fn system() -> Self {
        Self::at(
            Path::new("/"),
            Path::new(BOARD_DIR),
            Path::new(LOCAL_CONFIG),
            Store::system(),
        )
    }

    fn at(root: &Path, boards: &Path, local: &Path, store: Store) -> Self {
        let caps = Capabilities::discover(root);
        let (config, config_error) = match Config::load(boards, local, &caps.compatibles) {
            Ok(config) => (config, None),
            // A broken file must not leave the machine unmanaged: the
            // generic limits are safe everywhere.
            Err(error) => (
                Config::generic().unwrap_or_default(),
                Some(error.to_string()),
            ),
        };
        Context {
            root: root.to_path_buf(),
            caps,
            config,
            config_error,
            store,
        }
    }

    fn apply(&self, kernel: &dyn Kernel, profile: Profile) -> Outcome {
        let plan = plan::plan(profile, &self.config, &self.caps);
        let mut outcome = engine::apply(kernel, &self.store, profile, plan);
        if let Some(error) = &self.config_error {
            outcome.failed.push(format!("Power settings file: {error}"));
            if outcome.result == Verdict::Applied {
                outcome.result = Verdict::Partial;
            }
        }
        outcome
    }

    /// Apply `profile`. If it fails, put back the saved profile, or failing
    /// that the kernel's defaults, so the machine is never left half-way.
    fn apply_or_recover(
        &self,
        kernel: &dyn Kernel,
        profile: Profile,
        fallback: Profile,
    ) -> Outcome {
        let outcome = self.apply(kernel, profile);
        if outcome.result != Verdict::Failed {
            return outcome;
        }
        for recovery in [fallback, Profile::Normal] {
            if recovery != profile && self.apply(kernel, recovery).result != Verdict::Failed {
                break;
            }
        }
        outcome
    }

    fn record(&self, outcome: &Outcome) -> Result<()> {
        engine::ensure_parent(&self.store.status)?;
        fsutil::replace_file(&self.store.status, outcome.to_text())
    }
}

/// Root side: `set <profile>`, `restore` or `sync`.
pub(crate) fn run_root(args: &[String]) -> Result<()> {
    let _lock = crate::privileged::lock_at(Path::new(LOCK))?;
    // The desktop echoes changes we have already applied. Defer sysfs
    // discovery and configuration parsing until a transaction needs them.
    let context = std::cell::LazyCell::new(Context::system);
    match args {
        [command, key, value] if command == "defaults" => {
            Defaults::update(&Store::system(), key, value)
        }
        [command, profile] if command == "set" => {
            if profile == "automatic" {
                return automatic::select(&context, &SystemKernel);
            }
            let profile = Profile::parse(profile).ok_or_else(usage)?;
            set(&context, &SystemKernel, profile, true)
        }
        [command] if command == "boot" => restore(&context, &SystemKernel, false),
        [command] if command == "restore" => restore(&context, &SystemKernel, true),
        [command] if command == "sync" => sync(&SystemKernel),
        [command] if command == "reset" => reset(&context, &SystemKernel),
        _ => Err(usage()),
    }
}

pub(crate) fn usage() -> Error {
    Error::invalid(
        "usage: tillyos-settings power set automatic|normal|balanced|extreme | power defaults <setting> <mode> | power boot | power restore | power sync | power reset",
    )
}

/// Apply and save `profile`; tell power-profiles-daemon unless it asked.
fn set(context: &Context, kernel: &dyn Kernel, profile: Profile, tell_ppd: bool) -> Result<()> {
    let mut saved = Saved::load(&context.store.saved);
    if saved.automatic {
        saved.profile = effective(&context.store, saved);
    }
    let outcome = context.apply_or_recover(kernel, profile, saved.profile);
    context.record(&outcome)?;
    if outcome.result == Verdict::Failed {
        return Err(Error::invalid(
            outcome
                .error
                .unwrap_or_else(|| "the profile was not applied".into()),
        ));
    }
    if let Err(error) = saved.choose(profile).save(&context.store.saved) {
        context.record(&context.apply(kernel, saved.profile))?;
        return Err(error);
    }
    if saved.automatic {
        automatic::stop();
    }
    if tell_ppd {
        // The desktop's power menu shows the change; not essential.
        if let Err(error) = ppd::follow_tillyos(profile) {
            eprintln!("tillyos-settings: power-profiles-daemon: {error}");
        }
    }
    Ok(())
}

/// At boot and after resume: apply the saved profile again. Brightness is
/// never touched here, so a user's own brightness is kept.
fn restore(context: &Context, kernel: &dyn Kernel, notify_desktop: bool) -> Result<()> {
    let saved = Saved::load(&context.store.saved);
    let profile = if saved.automatic {
        automatic::initial(context)
    } else {
        saved.profile
    };
    let outcome = context.apply_or_recover(kernel, profile, Profile::Normal);
    context.record(&outcome)?;
    if notify_desktop && let Err(error) = ppd::follow_tillyos(profile) {
        eprintln!("tillyos-settings: power-profiles-daemon: {error}");
    }
    match outcome.result {
        Verdict::Failed => {
            Err(Error::invalid(outcome.error.unwrap_or_else(|| {
                "the saved profile was not applied".into()
            })))
        }
        _ => Ok(()),
    }
}

/// When the service stops (package removal): give the kernel its own
/// settings back, keeping the saved choice for the next start.
fn reset(context: &Context, kernel: &dyn Kernel) -> Result<()> {
    let outcome = context.apply(kernel, Profile::Normal);
    context.record(&outcome)?;
    match outcome.result {
        Verdict::Failed => Err(Error::invalid(
            outcome
                .error
                .unwrap_or_else(|| "the defaults were not restored".into()),
        )),
        _ => Ok(()),
    }
}

/// power-profiles-daemon's profile changed (the desktop's power menu, or
/// GNOME's low-battery power saver): follow it if it disagrees.
fn sync(kernel: &dyn Kernel) -> Result<()> {
    let Some(active) = ppd::active()? else {
        return Ok(());
    };
    let store = Store::system();
    let context = std::cell::LazyCell::new(Context::system);
    let mut saved = Saved::load(&store.saved);
    if saved.automatic {
        saved.profile = effective(&store, saved);
        if ppd::agrees(&active, saved.profile)
            || ppd::held()
            || (active == "power-saver" && automatic::initial(&context) == Profile::Extreme)
        {
            return Ok(());
        }
    }
    match ppd::profile_to_follow(&active, saved) {
        Some(profile) => set(&context, kernel, profile, false),
        None => Ok(()),
    }
}

fn last_change(store: &Store) -> Option<Outcome> {
    Outcome::parse(&fsutil::read_text(&store.status).ok()?)
}

fn effective(store: &Store, saved: Saved) -> Profile {
    if saved.automatic {
        active_profile(saved, last_change(store).as_ref())
    } else {
        saved.profile
    }
}

fn active_profile(saved: Saved, last: Option<&Outcome>) -> Profile {
    if saved.automatic {
        last.filter(|o| o.result != Verdict::Failed)
            .map_or(Profile::Normal, |o| o.profile)
    } else {
        saved.profile
    }
}

/// Keep the displayed mode, profile and failure details consistent even
/// when Automatic replaces the status file during a refresh.
pub(crate) struct Current {
    pub(crate) profile: Profile,
    pub(crate) automatic: bool,
    pub(crate) last: Option<Outcome>,
}

pub(crate) fn current() -> Current {
    let store = Store::system();
    let saved = Saved::load(&store.saved);
    let last = last_change(&store);
    Current {
        profile: active_profile(saved, last.as_ref()),
        automatic: saved.automatic,
        last,
    }
}

/// Switch to `mode` as the user: the root helper applies it, then this
/// makes the mode's per-user changes. `None` is Automatic. The window and
/// the desktop indicators (`power choose`) both come through here.
pub(crate) fn choose(mode: Option<Profile>) -> Result<()> {
    let Some(profile) = mode else {
        crate::privileged::request(Change::Automatic)?;
        if let Err(error) = session::animations_restore() {
            eprintln!("tillyos-settings: animations: {error}");
        }
        return Ok(());
    };
    let before = current().profile;
    crate::privileged::request(Change::Power(profile))?;
    session_changes(before, profile);
    Ok(())
}

/// `tillyos-settings power choose <mode>`.
pub(crate) fn choose_named(mode: &str) -> Result<()> {
    if mode == "automatic" {
        return choose(None);
    }
    choose(Some(Profile::parse(mode).ok_or_else(|| {
        Error::invalid("usage: tillyos-settings power choose automatic|normal|balanced|extreme")
    })?))
}

/// The per-user part of a switch from `before` to `after`, made
/// as the user once the root helper has applied `after`. Failures
/// are logged: the profile itself is already in force.
fn session_changes(before: Profile, after: Profile) {
    let context = Context::system();
    let wanted = context.config.profile(after).cloned().unwrap_or_default();
    if before != after
        && let (Some(percent), Some(backlight)) =
            (wanted.brightness_percent, &context.caps.backlight)
        && let Err(error) = session::lower_brightness(backlight, percent)
    {
        eprintln!("tillyos-settings: brightness: {error}");
    }
    let animations = if wanted.animations_off {
        session::animations_off()
    } else {
        session::animations_restore()
    };
    if let Err(error) = animations {
        eprintln!("tillyos-settings: animations: {error}");
    }
}

/// True if this machine has anything a profile can change.
pub(crate) fn is_available() -> bool {
    Capabilities::available(Path::new("/"))
}

/// `tillyos-settings power status`: everything a developer needs to see
/// what a profile did. Readable without root.
pub(crate) fn status_report() -> String {
    let context = Context::system();
    report(&context, &SystemKernel)
}

fn report(context: &Context, kernel: &dyn Kernel) -> String {
    let mut out = String::new();
    let saved = Saved::load(&context.store.saved);
    let read = |path: &Path| kernel.read(path).unwrap_or_else(|_| "?".to_owned());
    let last = last_change(&context.store);
    let _ = writeln!(
        out,
        "Profile: {}",
        active_profile(saved, last.as_ref()).as_str()
    );
    if saved.automatic {
        let _ = writeln!(out, "Mode: automatic");
    }
    match last {
        Some(outcome) => {
            let _ = writeln!(
                out,
                "Last change: {} {} ({} files written)",
                outcome.profile.as_str(),
                match outcome.result {
                    Verdict::Applied => "applied",
                    Verdict::Partial => "partly applied",
                    Verdict::Failed => "failed and was undone",
                },
                outcome.changed
            );
            for failed in &outcome.failed {
                let _ = writeln!(out, "  could not change: {failed}");
            }
            for unsupported in &outcome.unsupported {
                let _ = writeln!(out, "  not on this machine: {unsupported}");
            }
            if let Some(error) = &outcome.error {
                let _ = writeln!(out, "  error: {error}");
            }
        }
        None => {
            let _ = writeln!(out, "Last change: none this boot");
        }
    }
    let sources: Vec<String> = context
        .config
        .sources
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    let _ = writeln!(
        out,
        "Configuration: {}",
        if sources.is_empty() {
            "built-in generic limits".to_owned()
        } else {
            sources.join(", ")
        }
    );
    if let Some(error) = &context.config_error {
        let _ = writeln!(out, "  error: {error}");
    }
    match ppd::active() {
        Ok(Some(active)) => {
            let _ = writeln!(out, "power-profiles-daemon: {active}");
        }
        Ok(None) => {
            let _ = writeln!(out, "power-profiles-daemon: not running");
        }
        Err(error) => {
            let _ = writeln!(out, "power-profiles-daemon: {error}");
        }
    }

    let _ = writeln!(out, "\nCPU");
    let cpu_dir = context.root.join("sys/devices/system/cpu");
    let _ = writeln!(out, "  online: {}", read(&cpu_dir.join("online")));
    for policy in &context.caps.policies {
        let _ = writeln!(
            out,
            "  {} (CPUs {}): {}, {}–{} MHz, limit {} MHz, now {} MHz{}",
            policy.name,
            plan::cpu_range(&policy.cpus),
            read(&policy.dir.join("scaling_governor")),
            policy.min_khz / 1000,
            policy.max_khz / 1000,
            mhz(&read(&policy.dir.join("scaling_max_freq")), 1000),
            mhz(&read(&policy.dir.join("scaling_cur_freq")), 1000),
            policy
                .rate_limit
                .as_ref()
                .map(|p| format!(", rate_limit_us {}", read(p)))
                .unwrap_or_default(),
        );
    }
    if let Some(path) = &context.caps.energy_aware {
        let _ = writeln!(out, "  energy-aware scheduling: {}", read(path));
    }
    if let Some(path) = &context.caps.util_clamp_max {
        let _ = writeln!(out, "  sched_util_clamp_max: {}", read(path));
    }
    if let Some(gpu) = &context.caps.gpu {
        let _ = writeln!(
            out,
            "\nGPU {}: {}, {}–{} MHz, limit {} MHz, now {} MHz",
            gpu.name,
            read(&gpu.dir.join("governor")),
            gpu.min_hz() / 1_000_000,
            gpu.max_hz() / 1_000_000,
            mhz(&read(&gpu.dir.join("max_freq")), 1_000_000),
            mhz(&read(&gpu.dir.join("cur_freq")), 1_000_000),
        );
    }
    if let Some(path) = &context.caps.dirty_writeback {
        let _ = writeln!(out, "\nvm.dirty_writeback_centisecs: {}", read(path));
    }
    if let Some(backlight) = &context.caps.backlight {
        let _ = writeln!(
            out,
            "Backlight {}: {}/{}",
            backlight.name,
            read(&backlight.dir.join("brightness")),
            backlight.max
        );
    }
    if let Some(summary) = battery::Summary::read(&context.root) {
        let _ = writeln!(
            out,
            "{}",
            summary.report(battery::kernel_limit(&context.root))
        );
    }
    let baseline = engine::Baseline::load(&context.store.baseline).unwrap_or_default();
    let _ = writeln!(
        out,
        "Files changed from the boot defaults this boot: {}",
        baseline.len()
    );
    out
}

/// A frequency read from sysfs, in MHz.
fn mhz(text: &str, per_mhz: u64) -> String {
    text.parse::<u64>()
        .map(|value| (value / per_mhz).to_string())
        .unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tillyos::fsutil::TempDir;

    pub(super) fn context(dir: &Path) -> Result<Context> {
        caps::fake::magneton(dir)?;
        let store = Store::under(dir, &dir.join("run"), &dir.join("lib"));
        Ok(Context::at(
            dir,
            &dir.join("boards"),
            &dir.join("power.conf"),
            store,
        ))
    }

    #[test]
    fn profiles_have_stable_names() {
        for profile in Profile::ALL {
            assert_eq!(Profile::parse(profile.as_str()), Some(profile));
        }
        assert_eq!(Profile::parse("performance"), None);
    }

    #[test]
    fn restore_after_reboot_applies_the_saved_profile() -> Result<()> {
        let dir = TempDir::new("tillyos-power-mod-")?;
        let context = context(dir.path())?;
        Saved::default()
            .choose(Profile::Extreme)
            .save(&context.store.saved)?;
        restore(&context, &SystemKernel, false)?;
        let max = SystemKernel.read(
            &dir.path()
                .join("sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq"),
        )?;
        assert_eq!(max, "1375000");
        // The backlight is not something restore ever writes.
        assert_eq!(
            SystemKernel.read(
                &dir.path()
                    .join("sys/class/backlight/backlight_lcd0/brightness")
            )?,
            "577"
        );
        Ok(())
    }

    #[test]
    fn a_broken_settings_file_falls_back_to_the_generic_limits() -> Result<()> {
        let dir = TempDir::new("tillyos-power-mod-")?;
        fsutil::write(
            &dir.path().join("power.conf"),
            "[extreme]\ncpu.max = fast\n",
        )?;
        let context = context(dir.path())?;
        assert!(context.config_error.is_some());
        let outcome = context.apply(&SystemKernel, Profile::Extreme);
        assert_eq!(outcome.result, Verdict::Partial);
        assert!(outcome.failed[0].starts_with("Power settings file"));
        Ok(())
    }

    #[test]
    fn the_report_shows_the_hardware_and_the_limits() -> Result<()> {
        let dir = TempDir::new("tillyos-power-mod-")?;
        let context = context(dir.path())?;
        context.apply(&SystemKernel, Profile::Extreme);
        let report = report(&context, &SystemKernel);
        assert!(
            report.contains("policy6 (CPUs 6–7): schedutil, 774–2050 MHz, limit 1428 MHz"),
            "{report}"
        );
        assert!(report.contains("GPU 13000000.gpu"), "{report}");
        assert!(
            report.contains("Backlight backlight_lcd0: 577/1023"),
            "{report}"
        );
        Ok(())
    }
}
