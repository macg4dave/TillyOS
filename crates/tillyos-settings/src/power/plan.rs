//! From a profile, its configuration and the hardware to the writes that
//! apply it. Pure: nothing here touches the system.

use std::path::PathBuf;

use super::Profile;
use super::caps::Capabilities;
use super::config::{Config, Freq};

/// When a write happens within a transaction. CPUs come online before
/// their policy's limits change (an offline cluster's policy refuses
/// writes), and go offline last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Phase {
    Online,
    Limits,
    Offline,
}

/// One value written to one sysfs or procfs file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Setting {
    pub(crate) path: PathBuf,
    pub(crate) value: String,
    /// The value that gives the kernel its own behaviour back, where it is
    /// known without reading. Frequency limits need this: reading them
    /// back includes any thermal limit in force, which must never be
    /// recorded as the default.
    pub(crate) default: Option<String>,
    /// A failed core setting undoes the whole change: CPU availability and
    /// CPU limits decide whether the machine is usable. Anything else is
    /// skipped and reported.
    pub(crate) core: bool,
    /// What it is, for people.
    pub(crate) label: String,
    /// The CPUs whose CPUFreq policy holds the file. While all of them are
    /// offline the kernel refuses to read or write it, so it waits until
    /// they are back. Empty for files that are always there.
    pub(crate) cpus: Vec<u32>,
}

impl Setting {
    pub(crate) fn phase(&self) -> Phase {
        if self.path.ends_with("online") {
            if self.value == "0" {
                Phase::Offline
            } else {
                Phase::Online
            }
        } else {
            Phase::Limits
        }
    }
}

/// The writes for one profile, and what it asked for that this machine
/// does not have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) settings: Vec<Setting>,
    pub(crate) unsupported: Vec<String>,
}

pub(crate) fn plan(profile: Profile, config: &Config, caps: &Capabilities) -> Plan {
    let mut plan = Plan::default();
    let empty = super::config::ProfileConfig::default();
    let wanted = config.profile(profile).unwrap_or(&empty);
    let turbo = caps.turbo_available();

    for policy in &caps.policies {
        let cpus = cpu_range(&policy.cpus);
        let limit = policy
            .cpus
            .iter()
            .find_map(|cpu| wanted.cpu_max.get(cpu))
            .or(wanted.cpu_max_all.as_ref());
        let stock = caps.stock_khz(policy);
        let experimental = stock < policy.max_khz;
        if limit.is_some() || experimental {
            let khz = if experimental && turbo && profile == Profile::Turbo {
                policy.max_khz
            } else {
                policy.snap(match limit {
                    Some(Freq::Percent(percent)) => stock * u64::from(*percent) / 100,
                    Some(Freq::Khz(khz)) => (*khz).min(stock),
                    None => stock,
                })
            };
            plan.settings.push(Setting {
                path: policy.dir.join("scaling_max_freq"),
                value: khz.to_string(),
                default: Some(stock.to_string()),
                core: true,
                label: format!("Speed limit for CPUs {cpus}"),
                cpus: policy.cpus.clone(),
            });
        }
        if let Some(rate) = wanted.schedutil_rate_limit_us {
            match &policy.rate_limit {
                Some(path) => plan.settings.push(Setting {
                    path: path.clone(),
                    value: rate.to_string(),
                    default: None,
                    core: false,
                    label: format!("Speed change interval for CPUs {cpus}"),
                    cpus: policy.cpus.clone(),
                }),
                None => plan
                    .unsupported
                    .push(format!("Speed change interval for CPUs {cpus}")),
            }
        }
    }
    for cpu in wanted.cpu_max.keys() {
        if caps.policy_of(*cpu).is_none() {
            plan.unsupported.push(format!("Speed limit for CPU {cpu}"));
        }
    }
    if (wanted.cpu_max_all.is_some() || !wanted.cpu_max.is_empty()) && caps.policies.is_empty() {
        plan.unsupported.push("CPU speed limits".to_owned());
    }

    // Never every CPU: at least one that this list does not name stays up.
    let keeps_one = caps
        .cpus
        .iter()
        .any(|cpu| !wanted.cpu_offline.contains(cpu));
    for cpu in &wanted.cpu_offline {
        match caps.hotplug.iter().find(|(n, _)| n == cpu) {
            Some((_, path)) if keeps_one => plan.settings.push(Setting {
                path: path.clone(),
                value: "0".to_owned(),
                default: Some("1".to_owned()),
                core: true,
                label: format!("CPU {cpu} switched off"),
                cpus: Vec::new(),
            }),
            _ => plan.unsupported.push(format!("Switching off CPU {cpu}")),
        }
    }

    if let Some(limit) = wanted.gpu_max {
        match &caps.gpu {
            Some(gpu) => {
                let hz = gpu.snap(match limit {
                    Freq::Percent(percent) => gpu.max_hz() * u64::from(percent) / 100,
                    Freq::Khz(khz) => khz * 1000,
                });
                plan.settings.push(Setting {
                    path: gpu.dir.join("max_freq"),
                    value: hz.to_string(),
                    default: Some(gpu.max_hz().to_string()),
                    core: false,
                    label: "Graphics speed limit".to_owned(),
                    cpus: Vec::new(),
                });
            }
            None => plan.unsupported.push("Graphics speed limit".to_owned()),
        }
    }

    let simple = [
        (
            wanted.dirty_writeback_centisecs,
            &caps.dirty_writeback,
            "Disk write-back interval",
        ),
        (
            wanted.util_clamp_max,
            &caps.util_clamp_max,
            "Scheduler performance ceiling",
        ),
    ];
    for (value, path, label) in simple {
        let Some(value) = value else { continue };
        match path {
            Some(path) => plan.settings.push(Setting {
                path: path.clone(),
                value: value.to_string(),
                default: None,
                core: false,
                label: label.to_owned(),
                cpus: Vec::new(),
            }),
            None => plan.unsupported.push(label.to_owned()),
        }
    }
    plan
}

/// `0–5`, `6–7` or `0, 3`.
pub(crate) fn cpu_range(cpus: &[u32]) -> String {
    match cpus {
        [] => String::new(),
        [one] => one.to_string(),
        [first, .., last] if usize::try_from(last - first).ok() == Some(cpus.len() - 1) => {
            format!("{first}–{last}")
        }
        _ => cpus
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::caps::fake;
    use tillyos::error::Result;
    use tillyos::fsutil::TempDir;

    fn caps() -> Result<(TempDir, Capabilities)> {
        let dir = TempDir::new("tillyos-power-plan-")?;
        fake::magneton(dir.path())?;
        let caps = Capabilities::discover(dir.path());
        Ok((dir, caps))
    }

    fn value_of<'a>(plan: &'a Plan, suffix: &str) -> Option<&'a str> {
        plan.settings
            .iter()
            .find(|s| s.path.ends_with(suffix))
            .map(|s| s.value.as_str())
    }

    #[test]
    fn normal_writes_nothing_of_its_own() -> Result<()> {
        let (_dir, caps) = caps()?;
        assert_eq!(
            plan(Profile::Normal, &Config::generic()?, &caps),
            Plan::default()
        );
        Ok(())
    }

    #[test]
    fn turbo_is_explicit_and_preserves_stock_limits_in_other_modes() -> Result<()> {
        let (_dir, mut caps) = caps()?;
        let config = Config::generic()?;
        let path = "policy0/scaling_max_freq";
        assert!(!caps.turbo_available());
        let little = caps
            .policies
            .iter_mut()
            .find(|p| p.has(0))
            .ok_or_else(|| tillyos::Error::invalid("missing test cluster"))?;
        little.max_khz = 2_013_000;
        little.available_khz.push(little.max_khz);
        assert!(!caps.turbo_available());
        caps.compatibles
            .insert(0, "google,steelix-sku393218".into());
        assert!(caps.turbo_available());
        assert_eq!(
            value_of(&plan(Profile::Turbo, &config, &caps), path),
            Some("2013000")
        );
        assert_eq!(
            value_of(&plan(Profile::Normal, &config, &caps), path),
            Some("2000000")
        );
        assert_eq!(
            value_of(&plan(Profile::Extreme, &config, &caps), path),
            Some("1375000")
        );
        let big_path = "policy6/scaling_max_freq";
        assert!(value_of(&plan(Profile::Turbo, &config, &caps), big_path).is_none());
        for p in &mut caps.policies {
            if p.has(0) {
                p.max_khz = 2_000_000;
                p.available_khz.pop();
            }
            if p.has(6) {
                p.max_khz = 2_063_000;
                p.available_khz.push(p.max_khz);
            }
        }
        assert!(caps.turbo_available());
        assert_eq!(
            value_of(&plan(Profile::Turbo, &config, &caps), big_path),
            Some("2063000")
        );
        assert_eq!(
            value_of(&plan(Profile::Normal, &config, &caps), big_path),
            Some("2050000")
        );
        caps.policies.retain(|p| p.has(6));
        assert!(!caps.turbo_available());
        assert_eq!(
            value_of(&plan(Profile::Turbo, &config, &caps), big_path),
            Some("2050000")
        );
        Ok(())
    }

    #[test]
    fn percentages_snap_to_each_cluster_and_the_gpu() -> Result<()> {
        let (_dir, caps) = caps()?;
        let plan = plan(Profile::Extreme, &Config::generic()?, &caps);
        // 70% of 2.0 GHz is 1.4 GHz: the little cluster's 1.375 GHz OPP.
        assert_eq!(value_of(&plan, "policy0/scaling_max_freq"), Some("1375000"));
        // 70% of 2.05 GHz is 1.435 GHz: the big cluster's 1.428 GHz OPP.
        assert_eq!(value_of(&plan, "policy6/scaling_max_freq"), Some("1428000"));
        // 60% of 850 MHz is 510 MHz: the GPU's 487 MHz OPP.
        assert_eq!(value_of(&plan, "max_freq"), Some("487000000"));
        assert_eq!(value_of(&plan, "dirty_writeback_centisecs"), Some("1500"));
        // Each limit knows the kernel's own value to restore.
        let little = plan
            .settings
            .iter()
            .find(|s| s.path.ends_with("policy0/scaling_max_freq"));
        assert_eq!(little.and_then(|s| s.default.as_deref()), Some("2000000"));
        assert!(plan.unsupported.is_empty());
        Ok(())
    }

    #[test]
    fn per_cluster_limits_and_offline_cpus() -> Result<()> {
        let (_dir, caps) = caps()?;
        let mut config = Config::generic()?;
        config.extreme.cpu_max.insert(6, Freq::Khz(1_200_000));
        config.extreme.cpu_offline = vec![0, 7];
        config.extreme.schedutil_rate_limit_us = Some(5000);
        config.extreme.util_clamp_max = Some(768);
        let plan = plan(Profile::Extreme, &config, &caps);
        assert_eq!(value_of(&plan, "policy6/scaling_max_freq"), Some("1171000"));
        assert_eq!(value_of(&plan, "cpu7/online"), Some("0"));
        assert_eq!(
            plan.settings
                .iter()
                .filter(|s| s.path.ends_with("rate_limit_us"))
                .count(),
            2
        );
        // CPU 0 cannot be switched off; the fake kernel has no uclamp.
        assert_eq!(
            plan.unsupported,
            vec!["Switching off CPU 0", "Scheduler performance ceiling"]
        );
        let offline = plan
            .settings
            .iter()
            .find(|s| s.path.ends_with("cpu7/online"));
        assert_eq!(offline.map(Setting::phase), Some(Phase::Offline));
        assert!(offline.is_some_and(|s| s.core));
        Ok(())
    }

    #[test]
    fn every_cpu_is_never_switched_off() -> Result<()> {
        let (_dir, caps) = caps()?;
        let mut config = Config::generic()?;
        config.extreme.cpu_offline = (0..8).collect();
        let plan = plan(Profile::Extreme, &config, &caps);
        assert!(!plan.settings.iter().any(|s| s.path.ends_with("online")));
        assert_eq!(plan.unsupported.len(), 8);
        Ok(())
    }

    #[test]
    fn missing_hardware_is_listed_not_written() {
        let config = Config::generic().unwrap_or_default();
        let plan = plan(Profile::Extreme, &config, &Capabilities::default());
        assert!(plan.settings.is_empty());
        assert_eq!(
            plan.unsupported,
            vec![
                "CPU speed limits",
                "Graphics speed limit",
                "Disk write-back interval"
            ]
        );
    }

    #[test]
    fn the_shipped_steelix_file_is_valid_and_keeps_both_clusters() -> Result<()> {
        let (dir, caps) = caps()?;
        let boards = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../systems/chromebook_corsola/basesystem/usr/share/tillyos/power");
        let config = Config::load(&boards, &dir.path().join("none"), &caps.compatibles)?;
        assert_eq!(config.sources.len(), 1, "the board file was not chosen");
        let extreme = plan(Profile::Extreme, &config, &caps);
        assert!(extreme.unsupported.is_empty(), "{:?}", extreme.unsupported);
        assert!(!extreme.settings.iter().any(|s| s.path.ends_with("online")));
        assert_eq!(
            value_of(&extreme, "policy0/scaling_max_freq"),
            Some("1375000")
        );
        assert_eq!(
            value_of(&extreme, "policy6/scaling_max_freq"),
            Some("1171000")
        );
        // Balanced never limits more than Extreme.
        let balanced = plan(Profile::Balanced, &config, &caps);
        for profile in [&balanced, &extreme] {
            assert_eq!(profile.settings.len(), 2);
            assert!(
                profile
                    .settings
                    .iter()
                    .all(|s| s.path.ends_with("scaling_max_freq"))
            );
        }
        for policy in ["policy0/scaling_max_freq", "policy6/scaling_max_freq"] {
            let limit = |plan: &Plan| value_of(plan, policy).and_then(|v| v.parse::<u64>().ok());
            assert!(limit(&balanced) > limit(&extreme), "{policy}");
        }
        Ok(())
    }

    #[test]
    fn cpu_ranges_read_naturally() {
        assert_eq!(cpu_range(&[0, 1, 2, 3, 4, 5]), "0–5");
        assert_eq!(cpu_range(&[6]), "6");
        assert_eq!(cpu_range(&[0, 3]), "0, 3");
    }
}
