//! What this machine's kernel lets TillyOS change, read from sysfs and
//! procfs under a root directory (`/`, or a fake tree in tests). Nothing
//! here assumes a board: a missing or unreadable interface is simply absent,
//! and the profile skips what it would have changed.

use std::fs;
use std::path::{Path, PathBuf};

use tillyos::fsutil;
use tillyos::magneton_dtb::TurboCluster;

/// One CPUFreq policy (a cluster on big.LITTLE systems).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CpuPolicy {
    pub(crate) dir: PathBuf,
    /// `policyN`.
    pub(crate) name: String,
    /// The CPUs the policy covers (`related_cpus`).
    pub(crate) cpus: Vec<u32>,
    pub(crate) min_khz: u64,
    pub(crate) max_khz: u64,
    /// Ascending; empty when the driver does not list them.
    pub(crate) available_khz: Vec<u64>,
    /// `schedutil/rate_limit_us`, when the policy uses schedutil.
    pub(crate) rate_limit: Option<PathBuf>,
}

impl CpuPolicy {
    pub(crate) fn has(&self, cpu: u32) -> bool {
        self.cpus.contains(&cpu)
    }

    /// The highest offered frequency at or below `khz`, never below the
    /// policy minimum.
    pub(crate) fn snap(&self, khz: u64) -> u64 {
        snap(&self.available_khz, khz, self.min_khz, self.max_khz)
    }
}

/// A devfreq device (the GPU).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Devfreq {
    pub(crate) dir: PathBuf,
    pub(crate) name: String,
    /// Ascending, in Hz.
    pub(crate) available_hz: Vec<u64>,
}

impl Devfreq {
    pub(crate) fn max_hz(&self) -> u64 {
        self.available_hz.last().copied().unwrap_or(0)
    }

    pub(crate) fn min_hz(&self) -> u64 {
        self.available_hz.first().copied().unwrap_or(0)
    }

    pub(crate) fn snap(&self, hz: u64) -> u64 {
        snap(&self.available_hz, hz, self.min_hz(), self.max_hz())
    }
}

/// The display backlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Backlight {
    pub(crate) dir: PathBuf,
    pub(crate) name: String,
    pub(crate) max: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Capabilities {
    pub(crate) policies: Vec<CpuPolicy>,
    /// CPUs that can be taken offline, with their `online` file. The boot
    /// CPU usually has none.
    pub(crate) hotplug: Vec<(u32, PathBuf)>,
    /// Every CPU present.
    pub(crate) cpus: Vec<u32>,
    pub(crate) gpu: Option<Devfreq>,
    pub(crate) backlight: Option<Backlight>,
    pub(crate) dirty_writeback: Option<PathBuf>,
    pub(crate) util_clamp_max: Option<PathBuf>,
    pub(crate) energy_aware: Option<PathBuf>,
    /// The device tree's compatible strings, most specific first.
    pub(crate) compatibles: Vec<String>,
}

impl Capabilities {
    /// Always restore the rated ceiling on an experimental policy, even
    /// when the other cluster is offline and cannot be discovered.
    pub(crate) fn stock_khz(&self, policy: &CpuPolicy) -> u64 {
        if self
            .compatibles
            .iter()
            .any(|s| s == "google,steelix-sku393218")
        {
            let cluster = if policy.has(0) {
                TurboCluster::A55
            } else if policy.has(6) {
                TurboCluster::A76
            } else {
                return policy.max_khz;
            };
            return policy.max_khz.min(cluster.stock_khz());
        }
        policy.max_khz
    }

    pub(crate) fn turbo_available(&self) -> bool {
        let (Some(little), Some(big)) = (self.policy_of(0), self.policy_of(6)) else {
            return false;
        };
        if little.cpus != [0, 1, 2, 3, 4, 5] || big.cpus != [6, 7] {
            return false;
        }
        let trial = |p: &CpuPolicy, c: TurboCluster| {
            self.stock_khz(p) == c.stock_khz()
                && p.max_khz == c.trial_khz()
                && p.available_khz.contains(&c.stock_khz())
                && p.available_khz.contains(&c.trial_khz())
        };
        (trial(little, TurboCluster::A55) && big.max_khz == TurboCluster::A76.stock_khz())
            || (trial(big, TurboCluster::A76) && little.max_khz == TurboCluster::A55.stock_khz())
    }

    /// Read what `root` (normally `/`) offers.
    pub(crate) fn discover(root: &Path) -> Self {
        let sys = root.join("sys");
        let proc = root.join("proc");
        let cpu_dir = sys.join("devices/system/cpu");
        let cpus = cpu_list_file(&cpu_dir.join("present"));
        let hotplug = cpus
            .iter()
            .map(|&cpu| (cpu, cpu_dir.join(format!("cpu{cpu}/online"))))
            .filter(|(_, path)| path.is_file())
            .collect();
        Capabilities {
            policies: policies(&cpu_dir.join("cpufreq")),
            hotplug,
            cpus,
            gpu: gpu(&sys.join("class/devfreq")),
            backlight: backlight(&sys.join("class/backlight")),
            dirty_writeback: existing(proc.join("sys/vm/dirty_writeback_centisecs")),
            util_clamp_max: existing(proc.join("sys/kernel/sched_util_clamp_max")),
            energy_aware: existing(proc.join("sys/kernel/sched_energy_aware")),
            compatibles: compatibles(&root.join("proc/device-tree/compatible")),
        }
    }

    /// True if any profile can change something here.
    pub(crate) fn is_useful(&self) -> bool {
        !self.policies.is_empty() || self.gpu.is_some()
    }

    pub(crate) fn policy_of(&self, cpu: u32) -> Option<&CpuPolicy> {
        self.policies.iter().find(|policy| policy.has(cpu))
    }
}

fn snap(available: &[u64], wanted: u64, min: u64, max: u64) -> u64 {
    let wanted = wanted.clamp(min, max.max(min));
    available
        .iter()
        .copied()
        .filter(|&f| f <= wanted)
        .max()
        .or_else(|| available.first().copied())
        .unwrap_or(wanted)
}

fn existing(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

fn read_u64(path: &Path) -> Option<u64> {
    fsutil::read_text(path).ok()?.trim().parse().ok()
}

fn sorted_dirs(dir: &Path, prefix: &str) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PathBuf)> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            name.starts_with(prefix).then(|| (name, entry.path()))
        })
        .collect();
    // policy10 after policy9.
    found.sort_by_key(|(name, _)| (name.len(), name.clone()));
    found
}

fn policies(dir: &Path) -> Vec<CpuPolicy> {
    sorted_dirs(dir, "policy")
        .into_iter()
        .filter_map(|(name, dir)| {
            let cpus = cpu_list_file(&dir.join("related_cpus"));
            let min_khz = read_u64(&dir.join("cpuinfo_min_freq"))?;
            let max_khz = read_u64(&dir.join("cpuinfo_max_freq"))?;
            if cpus.is_empty() || !dir.join("scaling_max_freq").is_file() {
                return None;
            }
            let mut available_khz: Vec<u64> =
                fsutil::read_text(&dir.join("scaling_available_frequencies"))
                    .map(|text| {
                        text.split_whitespace()
                            .filter_map(|f| f.parse().ok())
                            .collect()
                    })
                    .unwrap_or_default();
            available_khz.sort_unstable();
            available_khz.dedup();
            let rate_limit = existing(dir.join("schedutil/rate_limit_us"));
            Some(CpuPolicy {
                dir,
                name,
                cpus,
                min_khz,
                max_khz,
                available_khz,
                rate_limit,
            })
        })
        .collect()
}

/// The GPU's devfreq device: one whose name or driver says GPU. Memory
/// and interconnect devfreq devices (CCI) follow the CPU and are left alone.
fn gpu(dir: &Path) -> Option<Devfreq> {
    const GPU_DRIVERS: [&str; 6] = ["panfrost", "panthor", "lima", "msm", "etnaviv", "mali"];
    sorted_dirs(dir, "").into_iter().find_map(|(name, dir)| {
        let driver = fs::read_link(dir.join("device/driver"))
            .ok()
            .and_then(|link| link.file_name()?.to_str().map(str::to_owned))
            .unwrap_or_default();
        let is_gpu = name.ends_with(".gpu") || GPU_DRIVERS.contains(&driver.as_str());
        if !is_gpu || !dir.join("max_freq").is_file() {
            return None;
        }
        let mut available_hz: Vec<u64> = fsutil::read_text(&dir.join("available_frequencies"))
            .ok()?
            .split_whitespace()
            .filter_map(|f| f.parse().ok())
            .collect();
        available_hz.sort_unstable();
        available_hz.dedup();
        (!available_hz.is_empty()).then_some(Devfreq {
            dir,
            name,
            available_hz,
        })
    })
}

/// The backlight systemd and the desktops would pick: firmware, then
/// platform, then raw.
fn backlight(dir: &Path) -> Option<Backlight> {
    let rank = |kind: &str| match kind {
        "firmware" => 0,
        "platform" => 1,
        "raw" => 2,
        _ => 3,
    };
    sorted_dirs(dir, "")
        .into_iter()
        .filter_map(|(name, dir)| {
            let max = u32::try_from(read_u64(&dir.join("max_brightness"))?).ok()?;
            let kind = fsutil::read_text(&dir.join("type")).unwrap_or_default();
            (max > 0).then(|| (rank(kind.trim()), Backlight { dir, name, max }))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, backlight)| backlight)
}

fn compatibles(path: &Path) -> Vec<String> {
    fsutil::read(path)
        .map(|bytes| {
            bytes
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .filter_map(|s| std::str::from_utf8(s).ok().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// A sysfs CPU list file such as `0-5` or `0-3,6`.
fn cpu_list_file(path: &Path) -> Vec<u32> {
    fsutil::read_text(path)
        .ok()
        .and_then(|text| super::config::parse_cpu_list(text.trim()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod fake {
    //! A fake Magneton-like sysfs for tests.

    use std::path::Path;

    use tillyos::error::Result;
    use tillyos::fsutil;

    pub(crate) const LITTLE: &str = "500000 774000 875000 975000 1075000 1175000 1275000 1375000 1500000 1618000 1666000 1733000 1800000 1866000 1933000 2000000";
    pub(crate) const BIG: &str = "774000 835000 919000 1003000 1087000 1171000 1255000 1342000 1428000 1514000 1600000 1700000 1797000 1866000 1933000 2050000";
    pub(crate) const GPU: &str = "299000000 390000000 487000000 533000000 579000000 625000000 671000000 717000000 763000000 809000000 850000000";

    pub(crate) fn file(root: &Path, path: &str, text: impl AsRef<[u8]>) -> Result<()> {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| tillyos::error::Error::invalid(e.to_string()))?;
        }
        fsutil::write(&path, text)
    }

    /// Write a two-cluster system under `root`.
    pub(crate) fn magneton(root: &Path) -> Result<()> {
        let cpu = "sys/devices/system/cpu";
        file(root, &format!("{cpu}/present"), "0-7\n")?;
        for n in 1..8 {
            file(root, &format!("{cpu}/cpu{n}/online"), "1\n")?;
        }
        for (policy, cpus, freqs, min, max) in [
            ("policy0", "0 1 2 3 4 5", LITTLE, "500000", "2000000"),
            ("policy6", "6 7", BIG, "774000", "2050000"),
        ] {
            let dir = format!("{cpu}/cpufreq/{policy}");
            file(root, &format!("{dir}/related_cpus"), format!("{cpus}\n"))?;
            file(root, &format!("{dir}/cpuinfo_min_freq"), format!("{min}\n"))?;
            file(root, &format!("{dir}/cpuinfo_max_freq"), format!("{max}\n"))?;
            file(root, &format!("{dir}/scaling_min_freq"), format!("{min}\n"))?;
            file(root, &format!("{dir}/scaling_max_freq"), format!("{max}\n"))?;
            file(
                root,
                &format!("{dir}/scaling_available_frequencies"),
                format!("{freqs} \n"),
            )?;
            file(root, &format!("{dir}/scaling_governor"), "schedutil\n")?;
            file(root, &format!("{dir}/schedutil/rate_limit_us"), "1000\n")?;
        }
        let gpu = "sys/class/devfreq/13000000.gpu";
        file(
            root,
            &format!("{gpu}/available_frequencies"),
            format!("{GPU}\n"),
        )?;
        file(root, &format!("{gpu}/max_freq"), "850000000\n")?;
        file(root, &format!("{gpu}/min_freq"), "299000000\n")?;
        file(root, &format!("{gpu}/governor"), "simple_ondemand\n")?;
        // The CCI follows the CPU; it must never be mistaken for the GPU.
        let cci = "sys/class/devfreq/cci";
        file(
            root,
            &format!("{cci}/available_frequencies"),
            "500000000 1400000000\n",
        )?;
        file(root, &format!("{cci}/max_freq"), "1400000000\n")?;
        let backlight = "sys/class/backlight/backlight_lcd0";
        file(root, &format!("{backlight}/max_brightness"), "1023\n")?;
        file(root, &format!("{backlight}/brightness"), "577\n")?;
        file(root, &format!("{backlight}/type"), "raw\n")?;
        file(root, "proc/sys/vm/dirty_writeback_centisecs", "500\n")?;
        file(root, "proc/sys/kernel/sched_energy_aware", "1\n")?;
        file(
            root,
            "proc/device-tree/compatible",
            b"google,steelix-sku393216\0google,steelix\0mediatek,mt8186\0",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tillyos::error::Result;
    use tillyos::fsutil::TempDir;

    #[test]
    fn a_two_cluster_system_is_found() -> Result<()> {
        let dir = TempDir::new("tillyos-power-caps-")?;
        fake::magneton(dir.path())?;
        let caps = Capabilities::discover(dir.path());
        assert_eq!(caps.policies.len(), 2);
        assert_eq!(caps.policies[0].cpus, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(caps.policies[1].max_khz, 2_050_000);
        assert!(caps.policies[1].rate_limit.is_some());
        // CPU 0 has no online file: it cannot be taken offline.
        assert_eq!(
            caps.hotplug.iter().map(|(cpu, _)| *cpu).collect::<Vec<_>>(),
            (1..8).collect::<Vec<_>>()
        );
        assert_eq!(
            caps.gpu.as_ref().map(|gpu| gpu.name.as_str()),
            Some("13000000.gpu")
        );
        assert_eq!(caps.backlight.as_ref().map(|b| b.max), Some(1023));
        assert!(caps.util_clamp_max.is_none());
        assert_eq!(caps.compatibles[1], "google,steelix");
        assert!(caps.is_useful());
        Ok(())
    }

    #[test]
    fn an_empty_system_has_nothing() -> Result<()> {
        let dir = TempDir::new("tillyos-power-caps-")?;
        let caps = Capabilities::discover(dir.path());
        assert_eq!(caps, Capabilities::default());
        assert!(!caps.is_useful());
        Ok(())
    }

    #[test]
    fn limits_snap_down_to_offered_frequencies() {
        let available = [500, 774, 875, 2000];
        assert_eq!(snap(&available, 800, 500, 2000), 774);
        assert_eq!(snap(&available, 100, 500, 2000), 500);
        assert_eq!(snap(&available, 9999, 500, 2000), 2000);
        // A driver that lists nothing takes the clamped value.
        assert_eq!(snap(&[], 9999, 500, 2000), 2000);
    }
}
