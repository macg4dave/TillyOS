//! Passive, privacy-conscious hardware inventory. No probing, network access,
//! root privileges, raw logs, MAC addresses, SSIDs or storage identifiers.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::board;
use crate::error::{Error, IoContext, Result, ensure};
use crate::firmware_log::{self, FirmwareLog};
use crate::policy::has_installer_diagnostics;
use crate::target::installed_packages;

#[derive(Debug, Serialize)]
pub struct Report {
    report_version: u32,
    architecture: &'static str,
    kernel: Option<String>,
    board: &'static str,
    memory_kib: Option<u64>,
    session_type: String,
    packages: BTreeMap<String, Option<String>>,
    modules: BTreeMap<String, bool>,
    /// Each TillyOS DKMS fix module installed for the running kernel. The
    /// trees build only for the kernel they were taken from, so after a
    /// kernel update these turn false and Debian's unpatched modules load.
    dkms_fixes: BTreeMap<String, bool>,
    sound_card_count: usize,
    drm_render_node_count: usize,
    storage: BTreeMap<String, Storage>,
    sdio_devices: Vec<Sdio>,
    rfkill: Vec<Radio>,
    wireless_interfaces: Vec<Wireless>,
    dns_server_count: usize,
    ipv6_address_count: usize,
    ipv6_global_scope_address_count: usize,
    kernel_taint: Option<u64>,
    installer_diagnostics_on_cmdline: Option<bool>,
    cpu_frequency_policy_count: usize,
    thermal_zones: Vec<ThermalZone>,
    batteries: Vec<Battery>,
    suspend: Suspend,
    firmware_log: Option<FirmwareLog>,
    physical_graphics_test: &'static str,
    physical_boot_test: &'static str,
    physical_wifi_test: &'static str,
}

#[derive(Debug, Serialize)]
struct Storage {
    sectors: Option<u64>,
    removable: Option<bool>,
    emmc_life_time: Option<[u8; 2]>,
    emmc_pre_eol_info: Option<u8>,
}

fn hex_byte(value: &str) -> Option<u8> {
    let digits = value.strip_prefix("0x")?;
    if digits.len() != 2 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u8::from_str_radix(digits, 16).ok()
}

fn emmc_life_time(value: &str) -> Option<[u8; 2]> {
    let mut bytes = value.split_whitespace();
    let wear = [hex_byte(bytes.next()?)?, hex_byte(bytes.next()?)?];
    bytes.next().is_none().then_some(wear)
}
#[derive(Debug, Serialize)]
struct Sdio {
    vendor: Option<String>,
    device: Option<String>,
    driver: Option<String>,
}
#[derive(Debug, Serialize)]
struct Radio {
    kind: Option<String>,
    soft_blocked: Option<bool>,
    hard_blocked: Option<bool>,
}
#[derive(Debug, Serialize)]
struct Wireless {
    driver: Option<String>,
    operstate: Option<String>,
    carrier: Option<bool>,
}

#[derive(Debug, Serialize)]
struct ThermalZone {
    kind: Option<String>,
    temperature_millicelsius: Option<i32>,
}
#[derive(Debug, Serialize)]
struct Battery {
    capacity_percent: Option<u64>,
    energy_full_microwatt_hours: Option<u64>,
    energy_design_microwatt_hours: Option<u64>,
}

#[derive(Debug, Serialize)]
struct Suspend {
    available_mem_modes: Vec<String>,
    selected_mem_mode: Option<String>,
    completed_since_boot: Option<u64>,
    failed_since_boot: Option<u64>,
}

fn suspend(root: &Path) -> Result<Suspend> {
    let power = root.join("sys/power");
    let modes = optional(&power.join("mem_sleep"))?.unwrap_or_default();
    let mut available_mem_modes = Vec::new();
    let mut selected_mem_mode = None;
    for token in modes.split_whitespace() {
        let selected = token
            .strip_prefix('[')
            .and_then(|mode| mode.strip_suffix(']'));
        let mode = selected.unwrap_or(token);
        safe_word(mode)?;
        if selected.is_some() {
            ensure(selected_mem_mode.is_none(), || {
                "multiple selected memory sleep modes".into()
            })?;
            selected_mem_mode = Some(mode.to_owned());
        }
        available_mem_modes.push(mode.to_owned());
    }
    ensure(
        available_mem_modes.is_empty() || selected_mem_mode.is_some(),
        || "no selected memory sleep mode".into(),
    )?;
    Ok(Suspend {
        available_mem_modes,
        selected_mem_mode,
        completed_since_boot: numeric_optional(&power.join("suspend_stats/success"))?,
        failed_since_boot: numeric_optional(&power.join("suspend_stats/fail"))?,
    })
}

/// Read the optional coreboot memory console when the running user has access.
/// It is not guaranteed to be UTF-8, and only validated tokens leave the parser.
fn firmware_console(root: &Path) -> Result<Option<FirmwareLog>> {
    let path = root.join("sys/firmware/log");
    match fs::read(&path) {
        Ok(bytes) => firmware_log::parse(&String::from_utf8_lossy(&bytes)).map(Some),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            Ok(None)
        }
        Err(source) => Err(Error::Io { path, source }),
    }
}

/// `root` is / on the device; tests supply a fixture. Only named proc/sysfs
/// fields are read, never uevent dumps or configuration containing credentials.
pub fn collect(root: &Path, session: &str) -> Result<Report> {
    let compatible = optional(&root.join("proc/device-tree/compatible"))?;
    let compatibles: Vec<&str> = compatible.as_deref().unwrap_or("").split('\0').collect();
    let board = if board::is_magneton(compatibles.iter().copied()) {
        "magneton"
    } else if compatibles.contains(&"mediatek,mt8186") {
        "mt8186-unconfirmed"
    } else {
        "unknown"
    };
    let kernel = word_optional(&root.join("proc/sys/kernel/osrelease"))?;
    let memory_kib = optional(&root.join("proc/meminfo"))?
        .as_deref()
        .and_then(|text| text.lines().find(|line| line.starts_with("MemTotal:")))
        .map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            ensure(fields.len() == 3 && fields[2] == "kB", || {
                "invalid MemTotal unit or fields".into()
            })?;
            number(fields[1], "MemTotal")
        })
        .transpose()?;
    let status = optional(&root.join("var/lib/dpkg/status"))?;
    let installed = installed_packages(status.as_deref().unwrap_or(""));
    let mut packages = BTreeMap::new();
    for package in [
        "libgl1-mesa-dri",
        "firmware-mediatek",
        "depthcharge-tools",
        "alsa-ucm-conf",
        "network-manager",
        "wireless-regdb",
        "mesa-vulkan-drivers",
        "gnome-keyring",
        "libpam-gnome-keyring",
        "pipewire",
        "wireplumber",
    ] {
        let version = installed.get(package).cloned();
        if let Some(version) = &version {
            safe_word(version)?;
        }
        packages.insert(package.to_owned(), version);
    }
    let modules = [
        "panfrost",
        "panthor",
        "mt7921s",
        "mt7921e",
        "mt76_sdio",
        "mtk_sd",
        "cfg80211",
        "mac80211",
        "snd",
        "snd_sof_mt8186",
        "mediatek_cpufreq",
        "mtk_cci_devfreq",
        "mtk_svs",
        "lvts_thermal",
        "btmtksdio",
    ]
    .into_iter()
    .map(|name| (name.into(), root.join("sys/module").join(name).is_dir()))
    .collect();
    let dkms_fixes = match &kernel {
        Some(kernel) => dkms_fixes(&root.join("lib/modules").join(kernel).join("updates/dkms"))?,
        None => BTreeMap::new(),
    };
    // /proc/asound/cards lists each card as " N [id ]: driver - name" plus a
    // continuation line; "--- no soundcards ---" when there are none.
    let sound_card_count = optional(&root.join("proc/asound/cards"))?
        .as_deref()
        .unwrap_or("")
        .lines()
        .filter(|line| {
            let line = line.trim_start();
            line.split_once(' ')
                .is_some_and(|(index, rest)| digits(index) && rest.trim_start().starts_with('['))
        })
        .count();
    let drm_render_node_count = directories(&root.join("dev/dri"))?
        .iter()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.strip_prefix("renderD").is_some_and(digits))
        })
        .count();
    let mut storage = BTreeMap::new();
    for device in directories(&root.join("sys/block"))? {
        let name = basename(&device)?;
        if name.strip_prefix("mmcblk").is_some_and(digits) {
            storage.insert(
                name,
                Storage {
                    sectors: numeric_optional(&device.join("size"))?,
                    removable: boolean_optional(&device.join("removable"))?,
                    emmc_life_time: optional(&device.join("device/life_time"))?
                        .as_deref()
                        .and_then(emmc_life_time),
                    emmc_pre_eol_info: optional(&device.join("device/pre_eol_info"))?
                        .as_deref()
                        .and_then(|value| hex_byte(value.trim())),
                },
            );
        }
    }
    let mut sdio_devices = Vec::new();
    for device in directories(&root.join("sys/bus/sdio/devices"))? {
        sdio_devices.push(Sdio {
            vendor: hex_optional(&device.join("vendor"))?,
            device: hex_optional(&device.join("device"))?,
            driver: driver(&device)?,
        });
    }
    let mut rfkill = Vec::new();
    for radio in directories(&root.join("sys/class/rfkill"))? {
        rfkill.push(Radio {
            kind: word_optional(&radio.join("type"))?,
            soft_blocked: boolean_optional(&radio.join("soft"))?,
            hard_blocked: boolean_optional(&radio.join("hard"))?,
        });
    }
    let mut wireless_interfaces = Vec::new();
    for interface in directories(&root.join("sys/class/net"))? {
        if interface.join("wireless").is_dir() || interface.join("phy80211").exists() {
            wireless_interfaces.push(Wireless {
                driver: driver(&interface.join("device"))?,
                operstate: word_optional(&interface.join("operstate"))?,
                carrier: carrier_optional(&interface.join("carrier"))?,
            });
        }
    }
    let dns_server_count = optional(&root.join("etc/resolv.conf"))?
        .as_deref()
        .unwrap_or("")
        .lines()
        .filter(|line| line.split_whitespace().next() == Some("nameserver"))
        .count();
    let ipv6_addresses = optional(&root.join("proc/net/if_inet6"))?.unwrap_or_default();
    let mut ipv6_address_count = 0;
    let mut ipv6_global_scope_address_count = 0;
    for line in ipv6_addresses
        .lines()
        .filter(|line| !line.trim().is_empty())
    {
        // proc has address, index, prefix, scope, flags and interface name.
        // Linux's scope 00 includes ULAs. This is inventory, not reachability.
        let scope = line
            .split_whitespace()
            .nth(3)
            .filter(|word| word.len() == 2 && word.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(|| Error::invalid("invalid IPv6 address scope"))?;
        ipv6_address_count += 1;
        if scope == "00" {
            ipv6_global_scope_address_count += 1;
        }
    }
    let cpu_frequency_policy_count =
        numbered_entries(&root.join("sys/devices/system/cpu/cpufreq"), "policy")?.len();
    let mut thermal_zones = Vec::new();
    for zone in numbered_entries(&root.join("sys/class/thermal"), "thermal_zone")? {
        let temperature_millicelsius = optional(&zone.join("temp"))?
            .map(|value| {
                value
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| Error::invalid("invalid thermal zone temperature"))
            })
            .transpose()?;
        thermal_zones.push(ThermalZone {
            kind: word_optional(&zone.join("type"))?,
            temperature_millicelsius,
        });
    }
    let mut batteries = Vec::new();
    for supply in directories(&root.join("sys/class/power_supply"))? {
        if optional(&supply.join("type"))?.is_some_and(|kind| kind.trim() == "Battery") {
            let capacity_percent = numeric_optional(&supply.join("capacity"))?;
            ensure(capacity_percent.is_none_or(|value| value <= 100), || {
                "invalid battery capacity percentage".into()
            })?;
            batteries.push(Battery {
                capacity_percent,
                energy_full_microwatt_hours: numeric_optional(&supply.join("energy_full"))?,
                energy_design_microwatt_hours: numeric_optional(
                    &supply.join("energy_full_design"),
                )?,
            });
        }
    }
    Ok(Report {
        report_version: 7,
        architecture: std::env::consts::ARCH,
        kernel,
        board,
        memory_kib,
        session_type: if matches!(session, "wayland" | "x11" | "tty") {
            session
        } else {
            "unknown"
        }
        .into(),
        packages,
        modules,
        dkms_fixes,
        sound_card_count,
        drm_render_node_count,
        storage,
        sdio_devices,
        rfkill,
        wireless_interfaces,
        dns_server_count,
        ipv6_address_count,
        ipv6_global_scope_address_count,
        kernel_taint: numeric_optional(&root.join("proc/sys/kernel/tainted"))?,
        installer_diagnostics_on_cmdline: optional(&root.join("proc/cmdline"))?
            .as_deref()
            .map(has_installer_diagnostics),
        cpu_frequency_policy_count,
        thermal_zones,
        batteries,
        suspend: suspend(root)?,
        firmware_log: firmware_console(root)?,
        physical_graphics_test: "not-run",
        physical_boot_test: "not-run",
        physical_wifi_test: "not-run",
    })
}

/// The modules the installer's DKMS trees build (their dkms.conf
/// `BUILT_MODULE_NAME`).
const DKMS_FIX_MODULES: [&str; 5] = [
    "ite-it6505",
    "snd-soc-mtk-common",
    "mtk-svs",
    "snd-sof",
    "cros_charge-control",
];

/// Each fix module by presence in the kernel's `updates/dkms`, in whichever
/// compression DKMS used.
fn dkms_fixes(dir: &Path) -> Result<BTreeMap<String, bool>> {
    let installed: Vec<String> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .map(|entry| Ok(entry.at(dir)?.file_name().to_string_lossy().into_owned()))
            .collect::<Result<_>>()?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => vec![],
        Err(source) => {
            return Err(Error::Io {
                path: dir.into(),
                source,
            });
        }
    };
    Ok(DKMS_FIX_MODULES
        .into_iter()
        .map(|module| {
            let present = installed.iter().any(|file| {
                file.strip_prefix(module)
                    .is_some_and(|ext| matches!(ext, ".ko" | ".ko.xz" | ".ko.zst" | ".ko.gz"))
            });
            (module.to_owned(), present)
        })
        .collect())
}

fn optional(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Io {
            path: path.into(),
            source,
        }),
    }
}
fn directories(path: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(source) => {
            return Err(Error::Io {
                path: path.into(),
                source,
            });
        }
    };
    let mut paths = entries
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()
        .at(path)?;
    paths.sort();
    Ok(paths)
}
fn numbered_entries(path: &Path, prefix: &str) -> Result<Vec<PathBuf>> {
    Ok(directories(path)?
        .into_iter()
        .filter(|entry| {
            entry
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix(prefix))
                .is_some_and(digits)
        })
        .collect())
}
fn basename(path: &Path) -> Result<String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| Error::invalid("invalid diagnostic field name"))?;
    safe_word(name)?;
    Ok(name.into())
}
fn safe_word(value: &str) -> Result<()> {
    ensure(
        !value.is_empty()
            && value.len() <= 256
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._+~:-".contains(&c)),
        || "invalid diagnostic token".into(),
    )
}
fn word_optional(path: &Path) -> Result<Option<String>> {
    optional(path)?
        .map(|value| {
            let value = value.trim();
            safe_word(value)?;
            Ok(value.into())
        })
        .transpose()
}
fn number(value: &str, field: &str) -> Result<u64> {
    ensure(digits(value), || {
        format!("invalid unsigned diagnostic field {field}")
    })?;
    value
        .parse()
        .map_err(|_| Error::invalid(format!("diagnostic field {field} overflow")))
}
fn digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit())
}
fn numeric_optional(path: &Path) -> Result<Option<u64>> {
    optional(path)?
        .map(|value| number(value.trim(), "sysfs counter"))
        .transpose()
}
fn boolean_optional(path: &Path) -> Result<Option<bool>> {
    numeric_optional(path)?
        .map(|value| match value {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::invalid("sysfs boolean must be 0 or 1")),
        })
        .transpose()
}

fn carrier_optional(path: &Path) -> Result<Option<bool>> {
    match boolean_optional(path) {
        // Linux reports EINVAL for carrier on an interface that is down.
        // Null means unavailable, rather than a measured lack of carrier.
        Err(Error::Io { source, .. }) if source.kind() == io::ErrorKind::InvalidInput => Ok(None),
        result => result,
    }
}
fn hex_optional(path: &Path) -> Result<Option<String>> {
    optional(path)?
        .map(|value| {
            let value = value.trim();
            ensure(
                value.len() == 6
                    && value.starts_with("0x")
                    && value[2..].bytes().all(|c| c.is_ascii_hexdigit()),
                || "invalid SDIO identifier".into(),
            )?;
            Ok(value.to_ascii_lowercase())
        })
        .transpose()
}
fn driver(path: &Path) -> Result<Option<String>> {
    let link = path.join("driver");
    match fs::read_link(&link) {
        Ok(target) => basename(&target).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Io { path: link, source }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::{TempDir, write};
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn put(root: &Path, name: &str, data: &str) -> Result<()> {
        let path = root.join(name);
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| Error::invalid("fixture parent missing"))?,
        )
        .at(&path)?;
        write(&path, data)
    }
    #[test]
    fn sdio_rfkill_and_versions_are_reported_without_private_data() -> Result<()> {
        let dir = TempDir::new("tillyos-hardware-")?;
        let root = dir.path();
        for (name, data) in [
            (
                "proc/device-tree/compatible",
                "google,steelix-sku393216\0mediatek,mt8186\0",
            ),
            ("proc/sys/kernel/osrelease", "7.3.4+deb13-arm64\n"),
            ("proc/meminfo", "MemTotal: 8000000 kB\n"),
            ("sys/bus/sdio/devices/mmc1:0001:1/vendor", "0x037a\n"),
            ("sys/bus/sdio/devices/mmc1:0001:1/device", "0x7901\n"),
            ("sys/class/rfkill/rfkill0/type", "wlan\n"),
            ("sys/class/rfkill/rfkill0/hard", "1\n"),
            ("sys/class/rfkill/rfkill0/soft", "0\n"),
            ("sys/class/net/wlan0/operstate", "down\n"),
            ("sys/class/net/wlan0/carrier", "0\n"),
            ("sys/class/net/wlan0/address", "PRIVATE-MAC"),
            ("sys/class/net/wlan0/ssid", "PRIVATE-SSID"),
            ("sys/bus/sdio/devices/mmc1:0001:1/serial", "PRIVATE-SERIAL"),
            ("etc/resolv.conf", "nameserver PRIVATE-DNS\n"),
            (
                "proc/net/if_inet6",
                "20010db8000000000000000000000001 02 40 00 80 wlan0\nfe800000000000000000000000000001 02 40 20 80 wlan0\n",
            ),
            ("proc/cmdline", "tillyos.log root=UUID=PRIVATE-UUID\n"),
            ("proc/sys/kernel/tainted", "0\n"),
            (
                "sys/devices/system/cpu/cpufreq/policy0/scaling_driver",
                "mediatek\n",
            ),
            (
                "sys/class/thermal/thermal_zone0/type",
                "cpu-little0-thermal\n",
            ),
            ("sys/class/thermal/thermal_zone0/temp", "45300\n"),
            ("sys/class/power_supply/BAT0/type", "Battery\n"),
            ("sys/class/power_supply/BAT0/capacity", "70\n"),
            ("sys/class/power_supply/BAT0/energy_full", "46800000\n"),
            (
                "sys/class/power_supply/BAT0/serial_number",
                "PRIVATE-SERIAL\n",
            ),
            (
                "var/lib/dpkg/status",
                "Package: firmware-mediatek\nStatus: install ok installed\nVersion: 20260916-1~bpo13+1\n",
            ),
        ] {
            put(root, name, data)?;
        }
        for name in [
            "sys/class/net/wlan0/wireless",
            "sys/module/mt7921s",
            "dev/dri",
            "sys/block/mmcblk0",
        ] {
            let path = root.join(name);
            fs::create_dir_all(&path).at(&path)?;
        }
        put(root, "dev/dri/renderD128", "")?;
        put(root, "sys/block/mmcblk0/size", "1000\n")?;
        put(root, "sys/block/mmcblk0/removable", "0\n")?;
        put(root, "sys/block/mmcblk0/device/life_time", "0x01 0x02\n")?;
        put(root, "sys/block/mmcblk0/device/pre_eol_info", "0x01\n")?;
        symlink(
            "../../../drivers/mt7921s",
            root.join("sys/bus/sdio/devices/mmc1:0001:1/driver"),
        )
        .at(root)?;
        let report = collect(root, "wayland")?;
        assert_eq!(report.board, "magneton");
        assert!(report.modules["mt7921s"]);
        assert_eq!(report.sdio_devices[0].driver.as_deref(), Some("mt7921s"));
        assert_eq!(report.sdio_devices[0].device.as_deref(), Some("0x7901"));
        assert_eq!(report.rfkill[0].hard_blocked, Some(true));
        assert_eq!(report.rfkill[0].soft_blocked, Some(false));
        assert_eq!(report.wireless_interfaces.len(), 1);
        assert_eq!(report.drm_render_node_count, 1);
        assert_eq!(report.storage["mmcblk0"].sectors, Some(1000));
        assert_eq!(report.storage["mmcblk0"].emmc_life_time, Some([1, 2]));
        assert_eq!(report.storage["mmcblk0"].emmc_pre_eol_info, Some(1));
        assert_eq!(report.dns_server_count, 1);
        assert_eq!(report.ipv6_address_count, 2);
        assert_eq!(report.ipv6_global_scope_address_count, 1);
        assert_eq!(report.kernel_taint, Some(0));
        assert_eq!(report.installer_diagnostics_on_cmdline, Some(true));
        assert_eq!(report.cpu_frequency_policy_count, 1);
        assert_eq!(
            report.thermal_zones[0].temperature_millicelsius,
            Some(45300)
        );
        assert_eq!(report.batteries[0].capacity_percent, Some(70));
        assert_eq!(
            report.batteries[0].energy_full_microwatt_hours,
            Some(46800000)
        );
        assert_eq!(
            report.packages["firmware-mediatek"].as_deref(),
            Some("20260916-1~bpo13+1")
        );
        let json = crate::repo::to_json(&report)?;
        assert!(!json.contains("PRIVATE"));
        assert!(!json.contains("20010db8"));
        assert_eq!(report.physical_wifi_test, "not-run");
        Ok(())
    }
    #[test]
    fn absent_fields_are_explicit_and_unconfirmed_boards_stay_unconfirmed() -> Result<()> {
        let dir = TempDir::new("tillyos-hardware-")?;
        let empty = collect(dir.path(), "untrusted-session")?;
        assert_eq!(empty.board, "unknown");
        assert_eq!(empty.session_type, "unknown");
        assert!(empty.kernel.is_none() && empty.sdio_devices.is_empty());
        assert_eq!(empty.cpu_frequency_policy_count, 0);
        assert!(empty.batteries.is_empty() && empty.thermal_zones.is_empty());
        assert_eq!(empty.installer_diagnostics_on_cmdline, None);
        put(
            dir.path(),
            "proc/device-tree/compatible",
            "google,steelix\0mediatek,mt8186\0",
        )?;
        assert_eq!(collect(dir.path(), "tty")?.board, "mt8186-unconfirmed");
        assert!(empty.dkms_fixes.is_empty());
        assert_eq!(empty.sound_card_count, 0);
        Ok(())
    }

    #[test]
    fn dkms_fixes_and_sound_cards_are_reported_for_the_running_kernel() -> Result<()> {
        let dir = TempDir::new("tillyos-dkms-")?;
        let root = dir.path();
        put(root, "proc/sys/kernel/osrelease", "7.3.4+deb13-arm64\n")?;
        let dkms = "lib/modules/7.3.4+deb13-arm64/updates/dkms";
        put(root, &format!("{dkms}/ite-it6505.ko.xz"), "")?;
        put(root, &format!("{dkms}/snd-soc-mtk-common.ko"), "")?;
        // Another kernel's build does not count for the running one.
        put(
            root,
            "lib/modules/7.3.6+deb13-arm64/updates/dkms/mtk-svs.ko",
            "",
        )?;
        put(
            root,
            "proc/asound/cards",
            " 0 [mt8186mt6366rt]: mt8186_mt6366 - mt8186_mt6366_rt1019_rt5682s\n                      Google-Steelix\n",
        )?;
        let report = collect(root, "wayland")?;
        assert!(report.dkms_fixes["ite-it6505"]);
        assert!(report.dkms_fixes["snd-soc-mtk-common"]);
        assert!(!report.dkms_fixes["mtk-svs"]);
        assert_eq!(report.sound_card_count, 1);
        put(root, "proc/asound/cards", "--- no soundcards ---\n")?;
        assert_eq!(collect(root, "wayland")?.sound_card_count, 0);
        Ok(())
    }

    #[test]
    fn dkms_fix_modules_match_the_installer_trees() -> Result<()> {
        let dkms = crate::repo::Repo::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .overlay()
            .join("usr/share/tillyos/dkms");
        let mut built = Vec::new();
        for tree in directories(&dkms)? {
            let conf = crate::fsutil::read_text(&tree.join("dkms.conf"))?;
            for line in conf.lines() {
                if let Some(value) = line.strip_prefix("BUILT_MODULE_NAME[") {
                    let name = value
                        .split_once("]=")
                        .map(|(_, name)| name.trim_matches('"'))
                        .ok_or_else(|| Error::invalid(format!("bad line {line:?}")))?;
                    built.push(name.to_owned());
                }
            }
        }
        built.sort();
        let mut expected = DKMS_FIX_MODULES.map(str::to_owned).to_vec();
        expected.sort();
        assert_eq!(built, expected);
        Ok(())
    }
    #[test]
    fn suspend_selection_and_current_boot_counters_are_reported() -> Result<()> {
        let dir = TempDir::new("tillyos-suspend-")?;
        let root = dir.path();
        let unknown = collect(root, "tty")?.suspend;
        assert!(unknown.available_mem_modes.is_empty() && unknown.selected_mem_mode.is_none());
        assert_eq!(unknown.completed_since_boot, None);
        put(root, "sys/power/mem_sleep", "s2idle [deep]\n")?;
        put(root, "sys/power/suspend_stats/success", "0\n")?;
        put(root, "sys/power/suspend_stats/fail", "1\n")?;
        let report = collect(root, "wayland")?.suspend;
        assert_eq!(report.available_mem_modes, ["s2idle", "deep"]);
        assert_eq!(report.selected_mem_mode.as_deref(), Some("deep"));
        assert_eq!(report.completed_since_boot, Some(0));
        assert_eq!(report.failed_since_boot, Some(1));
        Ok(())
    }

    #[test]
    fn firmware_console_reports_tokens_not_raw_text() -> Result<()> {
        let dir = TempDir::new("tillyos-firmware-log-")?;
        let root = dir.path();
        assert!(collect(root, "tty")?.firmware_log.is_none());
        let path = root.join("sys/firmware/log");
        fs::create_dir_all(root.join("sys/firmware")).at(root)?;
        let mut console = b"PRIVATE-HWID MAGNETON-XXXX\njumping to kernel\n\xff\xfe\n".to_vec();
        console.extend_from_slice(b"INFO:    wake up by R12_EINT_EVENT_B, timer_out = 0\n");
        console.extend_from_slice(b"\x15coreboot-v1 Fri bootblock starting (log level: 8)...\n");
        console.extend_from_slice(b"WDT: Last reset was cold boot\n");
        fs::write(&path, console).at(&path)?;
        let report = collect(root, "tty")?;
        let log = report
            .firmware_log
            .as_ref()
            .ok_or_else(|| Error::invalid("missing firmware log"))?;
        assert_eq!(log.boot_records, 2);
        let previous = log
            .previous_boot
            .as_ref()
            .ok_or_else(|| Error::invalid("missing previous boot"))?;
        assert_eq!(previous.firmware_wake_count, 1);
        assert!(!crate::repo::to_json(&report)?.contains("PRIVATE"));
        Ok(())
    }

    #[test]
    fn unreadable_firmware_console_does_not_block_inventory() -> Result<()> {
        let dir = TempDir::new("tillyos-firmware-permissions-")?;
        let root = dir.path();
        put(root, "proc/meminfo", "MemTotal: 8000000 kB\n")?;
        put(root, "sys/firmware/log", "jumping to kernel\n")?;
        let console = root.join("sys/firmware/log");
        fs::set_permissions(&console, fs::Permissions::from_mode(0o000)).at(&console)?;
        // Root with DAC override can still read a mode-000 file.
        if fs::File::open(&console).is_ok() {
            return Ok(());
        }
        let report = collect(root, "tty")?;
        assert!(report.firmware_log.is_none());
        assert_eq!(report.memory_kib, Some(8_000_000));
        Ok(())
    }

    #[test]
    fn malformed_external_values_fail_instead_of_reporting_false_success() -> Result<()> {
        for (name, data) in [
            ("sys/class/rfkill/rfkill0/hard", "2"),
            ("sys/bus/sdio/devices/mmc1:0001:1/vendor", "0xgggg"),
            ("sys/block/mmcblk0/size", "18446744073709551616"),
            ("proc/meminfo", "MemTotal: 4 MB"),
            ("proc/sys/kernel/osrelease", "invalid\nextra=value"),
            ("sys/class/thermal/thermal_zone0/temp", "invalid\n"),
            ("sys/power/mem_sleep", "s2idle [deep\n"),
            ("sys/power/mem_sleep", "[s2idle] [deep]\n"),
            ("sys/power/mem_sleep", "s2idle deep\n"),
            (
                "proc/net/if_inet6",
                "address index prefix invalid flags wlan0\n",
            ),
        ] {
            let dir = TempDir::new("tillyos-hardware-")?;
            put(dir.path(), name, data)?;
            assert!(
                collect(dir.path(), "tty").is_err(),
                "accepted {name}={data}"
            );
        }
        Ok(())
    }
}
