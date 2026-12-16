//! Applying a plan as one transaction.
//!
//! - **Reversible.** Before TillyOS first writes a file in a boot, it
//!   records the file's value (or the known kernel default) in the
//!   baseline, in `/run`. Every profile writes its own values and gives
//!   every other recorded file its baseline value back, so Normal is
//!   exactly the state the kernel booted with.
//! - **Idempotent.** Values are absolute; applying a profile twice changes
//!   nothing the second time.
//! - **Safe on failure.** If a core setting (CPU availability or a CPU
//!   limit) cannot be written, every write of the transaction is undone and
//!   the profile is reported as not applied. Other settings that fail are
//!   skipped and reported.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil;

use super::Profile;
use super::config::parse_cpu_list;
use super::plan::{Phase, Plan, Setting};

/// Reads and writes kernel files. Tests substitute one that fails on cue.
pub(crate) trait Kernel {
    fn read(&self, path: &Path) -> Result<String>;
    fn write(&self, path: &Path, value: &str) -> Result<()>;
}

/// The running system's files. Writes never create a file: a sysfs
/// attribute that has gone (an unplugged device) is an error, not a new
/// file in `/sys`.
pub(crate) struct SystemKernel;

impl Kernel for SystemKernel {
    fn read(&self, path: &Path) -> Result<String> {
        Ok(fsutil::read_text(path)?.trim().to_owned())
    }

    fn write(&self, path: &Path, value: &str) -> Result<()> {
        // Truncating, as the shell's `>` does: harmless on sysfs and procfs,
        // and a shorter value never leaves a longer one's tail behind.
        let mut file = OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(path)
            .at(path)?;
        file.write_all(value.as_bytes()).at(path)
    }
}

/// Where the engine keeps its state.
#[derive(Debug, Clone)]
pub(crate) struct Store {
    /// Values before TillyOS changed them, this boot.
    pub(crate) baseline: PathBuf,
    /// The chosen profile, kept across reboots.
    pub(crate) saved: PathBuf,
    /// The last transaction's outcome, for the window and `power status`.
    pub(crate) status: PathBuf,
    /// The only trees a transaction writes to. A baseline entry anywhere
    /// else is ignored, so the state file can never steer a root write.
    pub(crate) kernel_roots: Vec<PathBuf>,
}

impl Store {
    pub(crate) fn system() -> Self {
        Store::under(
            Path::new("/"),
            Path::new("/run/tillyos"),
            Path::new("/var/lib/tillyos"),
        )
    }

    /// State in `run` and `lib`, kernel files under `root`.
    pub(crate) fn under(root: &Path, run: &Path, lib: &Path) -> Self {
        Store {
            baseline: run.join("power-baseline"),
            saved: lib.join("power-profile"),
            status: run.join("power-status"),
            kernel_roots: vec![root.join("sys"), root.join("proc/sys")],
        }
    }

    fn may_write(&self, path: &Path) -> bool {
        path.is_absolute()
            && !path
                .components()
                .any(|c| c == std::path::Component::ParentDir)
            && self.kernel_roots.iter().any(|root| path.starts_with(root))
    }
}

/// How a transaction ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// Every setting the hardware supports was applied.
    Applied,
    /// Applied, but some settings could not be changed.
    Partial,
    /// Not applied; the previous settings are back.
    Failed,
}

impl Verdict {
    fn as_str(self) -> &'static str {
        match self {
            Verdict::Applied => "applied",
            Verdict::Partial => "partial",
            Verdict::Failed => "failed",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "applied" => Some(Verdict::Applied),
            "partial" => Some(Verdict::Partial),
            "failed" => Some(Verdict::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) profile: Profile,
    pub(crate) result: Verdict,
    /// Settings that this machine supports but that could not be changed.
    pub(crate) failed: Vec<String>,
    /// Settings this machine does not have.
    pub(crate) unsupported: Vec<String>,
    /// Why a failed profile was undone.
    pub(crate) error: Option<String>,
    /// Files written.
    pub(crate) changed: usize,
}

impl Outcome {
    pub(crate) fn to_text(&self) -> String {
        let mut text = format!(
            "profile={}\nresult={}\nchanged={}\n",
            self.profile.as_str(),
            self.result.as_str(),
            self.changed
        );
        for failed in &self.failed {
            text.push_str(&format!("failed={}\n", one_line(failed)));
        }
        for unsupported in &self.unsupported {
            text.push_str(&format!("unsupported={}\n", one_line(unsupported)));
        }
        if let Some(error) = &self.error {
            text.push_str(&format!("error={}\n", one_line(error)));
        }
        text
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut outcome = Outcome {
            profile: Profile::Normal,
            result: Verdict::Applied,
            failed: Vec::new(),
            unsupported: Vec::new(),
            error: None,
            changed: 0,
        };
        let (mut profile, mut result) = (false, false);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "profile" => {
                    outcome.profile = Profile::parse(value)?;
                    profile = true;
                }
                "result" => {
                    outcome.result = Verdict::parse(value)?;
                    result = true;
                }
                "changed" => outcome.changed = value.parse().ok()?,
                "failed" => outcome.failed.push(value.to_owned()),
                "unsupported" => outcome.unsupported.push(value.to_owned()),
                "error" => outcome.error = Some(value.to_owned()),
                _ => {}
            }
        }
        (profile && result).then_some(outcome)
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

/// One recorded file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    value: String,
    label: String,
    cpus: Vec<u32>,
}

/// The baseline file: `value<TAB>path<TAB>label<TAB>cpus` per line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Baseline {
    entries: BTreeMap<PathBuf, Entry>,
}

impl Baseline {
    pub(crate) fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Baseline::default());
        }
        let mut baseline = Baseline::default();
        for line in fsutil::read_text(path)?.lines() {
            let mut parts = line.split('\t');
            if let (Some(value), Some(file), Some(label)) =
                (parts.next(), parts.next(), parts.next())
            {
                let cpus = parse_cpu_list(parts.next().unwrap_or("")).unwrap_or_default();
                let entry = Entry {
                    value: value.to_owned(),
                    label: label.to_owned(),
                    cpus,
                };
                baseline.entries.insert(PathBuf::from(file), entry);
            }
        }
        Ok(baseline)
    }

    fn save(&self, path: &Path) -> Result<()> {
        let text: String = self
            .entries
            .iter()
            .map(|(file, entry)| {
                let cpus: Vec<String> = entry.cpus.iter().map(u32::to_string).collect();
                format!(
                    "{}\t{}\t{}\t{}\n",
                    entry.value,
                    file.display(),
                    entry.label,
                    cpus.join(",")
                )
            })
            .collect();
        ensure_parent(path)?;
        fsutil::replace_file(path, text)
    }

    pub(crate) fn get(&self, path: &Path) -> Option<&str> {
        self.entries.get(path).map(|entry| entry.value.as_str())
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Settings that give every recorded file its baseline value.
    fn restores(&self) -> Vec<Setting> {
        self.entries
            .iter()
            .map(|(path, entry)| Setting {
                path: path.clone(),
                value: entry.value.clone(),
                default: Some(entry.value.clone()),
                core: is_core(path),
                label: entry.label.clone(),
                cpus: entry.cpus.clone(),
            })
            .collect()
    }
}

/// `…/cpuN/online` → N.
fn cpu_of_online_file(path: &Path) -> Option<u32> {
    path.parent()?
        .file_name()?
        .to_str()?
        .strip_prefix("cpu")?
        .parse()
        .ok()
}

/// CPU availability and CPU limits.
fn is_core(path: &Path) -> bool {
    path.ends_with("online") || path.ends_with("scaling_max_freq")
}

pub(crate) fn ensure_parent(path: &Path) -> Result<()> {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            std::fs::create_dir_all(parent).at(parent)
        }
        _ => Ok(()),
    }
}

/// Apply `plan` for `profile`, restoring every other recorded file.
pub(crate) fn apply(kernel: &dyn Kernel, store: &Store, profile: Profile, plan: Plan) -> Outcome {
    let mut outcome = Outcome {
        profile,
        result: Verdict::Applied,
        failed: Vec::new(),
        unsupported: plan.unsupported,
        error: None,
        changed: 0,
    };
    let mut baseline = match Baseline::load(&store.baseline) {
        Ok(baseline) => baseline,
        Err(error) => {
            // Without the baseline nothing could be undone: change nothing.
            outcome.result = Verdict::Failed;
            outcome.error = Some(error.to_string());
            return outcome;
        }
    };

    // The profile's own values win over the restores.
    let mut targets: BTreeMap<PathBuf, Setting> = baseline
        .restores()
        .into_iter()
        .filter(|setting| store.may_write(&setting.path))
        .map(|setting| (setting.path.clone(), setting))
        .collect();
    for setting in plan.settings {
        targets.insert(setting.path.clone(), setting);
    }
    // A policy whose CPUs all end up offline refuses its files; they are
    // written when the CPUs come back.
    let offline: Vec<u32> = targets
        .values()
        .filter(|s| s.phase() == Phase::Offline)
        .filter_map(|s| cpu_of_online_file(&s.path))
        .collect();
    let mut targets: Vec<Setting> = targets
        .into_values()
        .filter(|s| s.cpus.is_empty() || !s.cpus.iter().all(|cpu| offline.contains(cpu)))
        .collect();
    targets.sort_by_key(Setting::phase);

    let mut written: Vec<(PathBuf, String)> = Vec::new();
    for setting in targets {
        let step = write_one(kernel, store, &mut baseline, &setting);
        match step {
            Ok(Some(previous)) => written.push((setting.path.clone(), previous)),
            Ok(None) => {}
            Err(error) if setting.core => {
                let undo = rollback(kernel, &written);
                outcome.result = Verdict::Failed;
                outcome.error = Some(match undo {
                    Ok(()) => format!("{}: {error}", setting.label),
                    Err(undo) => format!("{}: {error}; undoing: {undo}", setting.label),
                });
                outcome.changed = 0;
                return outcome;
            }
            Err(_) => outcome.failed.push(setting.label.clone()),
        }
    }
    outcome.changed = written.len();
    if !outcome.failed.is_empty() {
        outcome.result = Verdict::Partial;
    }
    outcome
}

/// Write one setting. `Ok(Some(previous))` if it wrote, `Ok(None)` if the
/// file already had the value.
fn write_one(
    kernel: &dyn Kernel,
    store: &Store,
    baseline: &mut Baseline,
    setting: &Setting,
) -> Result<Option<String>> {
    let current = kernel.read(&setting.path)?;
    // Frequency limits read back the effective limit, thermal limits
    // included, so they are always written; others only when different.
    if current == setting.value && setting.default.is_none() {
        return Ok(None);
    }
    if baseline.get(&setting.path).is_none() {
        let original = setting.default.clone().unwrap_or_else(|| current.clone());
        let entry = Entry {
            value: original,
            label: setting.label.clone(),
            cpus: setting.cpus.clone(),
        };
        baseline.entries.insert(setting.path.clone(), entry);
        // Recorded before the write, so a crash cannot lose the original.
        baseline.save(&store.baseline)?;
    }
    kernel.write(&setting.path, &setting.value)?;
    let previous = match &setting.default {
        // The previous request, not the thermally limited read-back.
        Some(_)
            if setting.path.ends_with("scaling_max_freq") || setting.path.ends_with("max_freq") =>
        {
            current_request(baseline, &setting.path, &current)
        }
        _ => current,
    };
    Ok(Some(previous))
}

/// The value to restore a frequency limit to when undoing: what was read,
/// unless it is above the hardware default recorded in the baseline.
fn current_request(baseline: &Baseline, path: &Path, read: &str) -> String {
    match (baseline.get(path), read.parse::<u64>()) {
        (Some(default), Ok(read)) if default.parse::<u64>().is_ok_and(|d| read > d) => {
            default.to_owned()
        }
        _ => read.to_owned(),
    }
}

fn rollback(kernel: &dyn Kernel, written: &[(PathBuf, String)]) -> Result<()> {
    let mut errors = Vec::new();
    for (path, previous) in written.iter().rev() {
        if let Err(error) = kernel.write(path, previous) {
            errors.push(error.to_string());
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Error::invalid(errors.join("; ")))
    }
}

/// The saved profile, and the profile before Extreme (for leaving Extreme
/// from the desktop's power menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Saved {
    pub(crate) automatic: bool,
    pub(crate) profile: Profile,
    pub(crate) previous: Profile,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            automatic: true,
            profile: Profile::Normal,
            previous: Profile::Normal,
        }
    }
}

// Only persistent preferences use this path. Runtime stamps must still
// notify watchers, and kernel writes must still reconcile device state.
pub(super) fn save_choice(path: &Path, text: String) -> Result<()> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == text.len() as u64)
        && std::fs::read(path).is_ok_and(|bytes| bytes == text.as_bytes())
    {
        return Ok(());
    }
    ensure_parent(path)?;
    fsutil::replace_file(path, text)
}

impl Saved {
    /// Existing profile files are explicit manual choices.
    pub(crate) fn load(path: &Path) -> Self {
        let Ok(text) = fsutil::read_text(path) else {
            return Saved::default();
        };
        let mut saved = Saved {
            automatic: false,
            ..Saved::default()
        };
        for line in text.lines() {
            match line.split_once('=') {
                Some(("profile", value)) => {
                    saved.automatic = value.trim() == "automatic";
                    saved.profile = Profile::parse(value.trim()).unwrap_or(Profile::Normal);
                }
                Some(("previous", value)) => {
                    saved.previous = Profile::parse(value.trim()).unwrap_or(Profile::Normal);
                }
                _ => {}
            }
        }
        saved
    }

    pub(crate) fn save(self, path: &Path) -> Result<()> {
        save_choice(
            path,
            format!(
                "# Written by TillyOS Settings.\nprofile={}\nprevious={}\n",
                if self.automatic {
                    "automatic"
                } else {
                    self.profile.as_str()
                },
                self.previous.as_str()
            ),
        )
    }

    /// The saved state after choosing `profile`.
    pub(crate) fn choose(self, profile: Profile) -> Self {
        Saved {
            automatic: false,
            profile,
            previous: if self.profile == Profile::Extreme {
                self.previous
            } else {
                self.profile
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    use super::*;
    use crate::power::caps::{Capabilities, fake};
    use crate::power::config::Config;
    use crate::power::plan::plan;
    use tillyos::fsutil::TempDir;

    /// The real files, with chosen paths that refuse writes.
    #[derive(Default)]
    struct Flaky {
        refuse: RefCell<BTreeSet<PathBuf>>,
        written: RefCell<Vec<(PathBuf, String)>>,
    }

    impl Kernel for Flaky {
        fn read(&self, path: &Path) -> Result<String> {
            SystemKernel.read(path)
        }
        fn write(&self, path: &Path, value: &str) -> Result<()> {
            if self.refuse.borrow().iter().any(|p| path.ends_with(p)) {
                return Err(Error::invalid(format!("{}: device busy", path.display())));
            }
            self.written
                .borrow_mut()
                .push((path.to_path_buf(), value.to_owned()));
            SystemKernel.write(path, value)
        }
    }

    /// Like Linux: a CPUFreq policy whose CPUs are all offline refuses to
    /// read or write its files (EBUSY).
    struct Hotplug<'a> {
        root: &'a Path,
    }

    impl Hotplug<'_> {
        fn check(&self, path: &Path) -> Result<()> {
            let cpu = self.root.join("sys/devices/system/cpu");
            let offline = |n: u32| {
                SystemKernel
                    .read(&cpu.join(format!("cpu{n}/online")))
                    .is_ok_and(|v| v == "0")
            };
            if path.starts_with(cpu.join("cpufreq/policy6")) && offline(6) && offline(7) {
                return Err(Error::invalid(format!("{}: device busy", path.display())));
            }
            Ok(())
        }
    }

    impl Kernel for Hotplug<'_> {
        fn read(&self, path: &Path) -> Result<String> {
            self.check(path)?;
            SystemKernel.read(path)
        }
        fn write(&self, path: &Path, value: &str) -> Result<()> {
            self.check(path)?;
            SystemKernel.write(path, value)
        }
    }

    struct System {
        dir: TempDir,
        caps: Capabilities,
        store: Store,
        config: Config,
    }

    impl System {
        fn new() -> Result<Self> {
            let dir = TempDir::new("tillyos-power-engine-")?;
            fake::magneton(dir.path())?;
            let caps = Capabilities::discover(dir.path());
            let store = Store::under(dir.path(), &dir.path().join("run"), &dir.path().join("lib"));
            let mut config = Config::generic()?;
            config.extreme.cpu_offline = vec![7];
            config.extreme.schedutil_rate_limit_us = Some(5000);
            Ok(System {
                dir,
                caps,
                store,
                config,
            })
        }

        fn apply(&self, kernel: &dyn Kernel, profile: Profile) -> Outcome {
            apply(
                kernel,
                &self.store,
                profile,
                plan(profile, &self.config, &self.caps),
            )
        }

        fn read(&self, path: &str) -> String {
            SystemKernel
                .read(&self.dir.path().join(path))
                .unwrap_or_default()
        }

        /// Every file a profile may touch, and its value.
        fn snapshot(&self) -> Vec<(String, String)> {
            [
                "sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq",
                "sys/devices/system/cpu/cpufreq/policy6/scaling_max_freq",
                "sys/devices/system/cpu/cpufreq/policy0/schedutil/rate_limit_us",
                "sys/devices/system/cpu/cpufreq/policy6/schedutil/rate_limit_us",
                "sys/devices/system/cpu/cpu7/online",
                "sys/class/devfreq/13000000.gpu/max_freq",
                "proc/sys/vm/dirty_writeback_centisecs",
            ]
            .iter()
            .map(|path| ((*path).to_owned(), self.read(path)))
            .collect()
        }
    }

    #[test]
    fn every_profile_round_trips_to_the_boot_state() -> Result<()> {
        let system = System::new()?;
        let boot = system.snapshot();
        let kernel = SystemKernel;

        let extreme = system.apply(&kernel, Profile::Extreme);
        assert_eq!(extreme.result, Verdict::Applied, "{extreme:?}");
        assert_eq!(system.read("sys/devices/system/cpu/cpu7/online"), "0");
        assert_eq!(
            system.read("sys/devices/system/cpu/cpufreq/policy0/schedutil/rate_limit_us"),
            "5000"
        );

        // Balanced keeps its own limits and gives back what only Extreme set.
        let balanced = system.apply(&kernel, Profile::Balanced);
        assert_eq!(balanced.result, Verdict::Applied);
        assert_eq!(system.read("sys/devices/system/cpu/cpu7/online"), "1");
        assert_eq!(
            system.read("sys/devices/system/cpu/cpufreq/policy0/schedutil/rate_limit_us"),
            "1000"
        );
        assert_eq!(
            system.read("sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq"),
            "1800000"
        );
        assert_eq!(system.read("proc/sys/vm/dirty_writeback_centisecs"), "500");

        let normal = system.apply(&kernel, Profile::Normal);
        assert_eq!(normal.result, Verdict::Applied);
        assert_eq!(system.snapshot(), boot);

        // Again: nothing left to change except the always-written limits.
        let again = system.apply(&kernel, Profile::Normal);
        assert_eq!(again.result, Verdict::Applied);
        assert_eq!(system.snapshot(), boot);
        Ok(())
    }

    #[test]
    fn a_thermally_limited_read_back_is_never_recorded_as_the_default() -> Result<()> {
        let system = System::new()?;
        // The thermal governor has the big cluster at 1.6 GHz right now.
        fake::file(
            system.dir.path(),
            "sys/devices/system/cpu/cpufreq/policy6/scaling_max_freq",
            "1600000\n",
        )?;
        system.apply(&SystemKernel, Profile::Extreme);
        system.apply(&SystemKernel, Profile::Normal);
        assert_eq!(
            system.read("sys/devices/system/cpu/cpufreq/policy6/scaling_max_freq"),
            "2050000"
        );
        Ok(())
    }

    #[test]
    fn a_failed_core_setting_undoes_the_whole_profile() -> Result<()> {
        let system = System::new()?;
        let boot = system.snapshot();
        let kernel = Flaky::default();
        kernel
            .refuse
            .borrow_mut()
            .insert(PathBuf::from("cpu7/online"));

        let outcome = system.apply(&kernel, Profile::Extreme);
        assert_eq!(outcome.result, Verdict::Failed);
        assert!(
            outcome
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with("CPU 7 switched off")),
            "{outcome:?}"
        );
        // The limits were written before CPU 7 failed, then undone.
        let little = system
            .dir
            .path()
            .join("sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq");
        let writes: Vec<String> = kernel
            .written
            .borrow()
            .iter()
            .filter(|(path, _)| *path == little)
            .map(|(_, value)| value.clone())
            .collect();
        assert_eq!(writes, vec!["1375000", "2000000"]);
        assert_eq!(system.snapshot(), boot);
        Ok(())
    }

    #[test]
    fn a_whole_cluster_offline_survives_reapplying_and_comes_back() -> Result<()> {
        let mut system = System::new()?;
        system.config.extreme.cpu_offline = vec![6, 7];
        let boot = system.snapshot();
        let root = system.dir.path().to_path_buf();
        let kernel = Hotplug { root: &root };

        let outcome = system.apply(&kernel, Profile::Extreme);
        assert_eq!(outcome.result, Verdict::Applied, "{outcome:?}");
        assert_eq!(system.read("sys/devices/system/cpu/cpu6/online"), "0");

        // After resume: the kernel no longer shows the big cluster's policy.
        system.caps.policies.retain(|policy| !policy.has(6));
        let again = system.apply(&kernel, Profile::Extreme);
        assert_eq!(again.result, Verdict::Applied, "{again:?}");

        // Normal brings the CPUs back first, then their limits.
        let normal = system.apply(&kernel, Profile::Normal);
        assert_eq!(normal.result, Verdict::Applied, "{normal:?}");
        assert_eq!(system.snapshot(), boot);
        Ok(())
    }

    #[test]
    fn a_failed_optional_setting_is_reported_and_the_rest_applies() -> Result<()> {
        let system = System::new()?;
        let kernel = Flaky::default();
        kernel
            .refuse
            .borrow_mut()
            .insert(PathBuf::from("13000000.gpu/max_freq"));
        let outcome = system.apply(&kernel, Profile::Extreme);
        assert_eq!(outcome.result, Verdict::Partial);
        assert_eq!(outcome.failed, vec!["Graphics speed limit"]);
        assert_eq!(system.read("sys/devices/system/cpu/cpu7/online"), "0");
        assert_eq!(
            system.read("sys/class/devfreq/13000000.gpu/max_freq"),
            "850000000"
        );
        Ok(())
    }

    #[test]
    fn the_baseline_survives_between_transactions() -> Result<()> {
        let system = System::new()?;
        system.apply(&SystemKernel, Profile::Extreme);
        let baseline = Baseline::load(&system.store.baseline)?;
        assert_eq!(
            baseline.get(
                &system
                    .dir
                    .path()
                    .join("sys/devices/system/cpu/cpufreq/policy0/schedutil/rate_limit_us")
            ),
            Some("1000")
        );
        // A second Extreme must not record its own values as the defaults.
        system.apply(&SystemKernel, Profile::Extreme);
        assert_eq!(Baseline::load(&system.store.baseline)?, baseline);
        Ok(())
    }

    #[test]
    fn a_baseline_entry_outside_the_kernel_trees_is_never_written() -> Result<()> {
        let system = System::new()?;
        let victim = system.dir.path().join("etc/shadow");
        fake::file(system.dir.path(), "etc/shadow", "secret\n")?;
        let escape = system.dir.path().join("sys/../etc/shadow");
        engine_baseline_file(
            &system.store.baseline,
            &format!(
                "owned\t{}\tx\t\nowned\t{}\tx\t\n",
                victim.display(),
                escape.display()
            ),
        )?;
        let outcome = system.apply(&SystemKernel, Profile::Normal);
        assert_eq!(outcome.result, Verdict::Applied);
        assert_eq!(SystemKernel.read(&victim)?, "secret");
        Ok(())
    }

    fn engine_baseline_file(path: &Path, text: &str) -> Result<()> {
        ensure_parent(path)?;
        fsutil::write(path, text)
    }

    #[test]
    fn outcomes_survive_the_status_file() {
        let outcome = Outcome {
            profile: Profile::Extreme,
            result: Verdict::Partial,
            failed: vec!["Graphics speed limit".into()],
            unsupported: vec!["Switching off CPU 0".into()],
            error: Some("two\nlines".into()),
            changed: 4,
        };
        let parsed = Outcome::parse(&outcome.to_text());
        assert_eq!(
            parsed.as_ref().map(|o| o.error.as_deref()),
            Some(Some("two lines"))
        );
        assert_eq!(
            parsed.map(|o| (o.profile, o.result, o.failed, o.changed)),
            Some((
                Profile::Extreme,
                Verdict::Partial,
                vec!["Graphics speed limit".to_owned()],
                4
            ))
        );
        assert!(Outcome::parse("garbage").is_none());
    }

    #[test]
    fn identical_preferences_keep_the_same_file() -> Result<()> {
        let dir = TempDir::new("tillyos-saved-choice-")?;
        let path = dir.path().join("profile");
        let original = Saved::default();
        original.save(&path)?;
        let link = dir.path().join("original");
        std::fs::hard_link(&path, &link).at(&link)?;
        original.save(&path)?;
        // The other link still points at the original after a no-op.
        fsutil::write(&link, "profile=balanced\n")?;
        assert_eq!(Saved::load(&path).profile, Profile::Balanced);
        original.save(&path)?;
        assert_eq!(Saved::load(&path), original);
        assert_eq!(Saved::load(&link).profile, Profile::Balanced);
        Ok(())
    }

    #[test]
    fn saved_profiles_remember_what_was_before_extreme() -> Result<()> {
        let dir = TempDir::new("tillyos-power-saved-")?;
        let path = dir.path().join("state/power-profile");
        assert_eq!(Saved::load(&path), Saved::default());
        let saved = Saved::default()
            .choose(Profile::Balanced)
            .choose(Profile::Extreme);
        assert_eq!(saved.previous, Profile::Balanced);
        // Re-applying Extreme keeps the profile to go back to.
        assert_eq!(saved.choose(Profile::Extreme).previous, Profile::Balanced);
        saved.save(&path)?;
        assert_eq!(Saved::load(&path), saved);
        fsutil::write(&path, "profile=turbo\n")?;
        assert_eq!(Saved::load(&path).profile, Profile::Normal);
        Ok(())
    }
}
