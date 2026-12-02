//! Passive, privacy-conscious hardware inventory. No probing, network access,
//! root privileges, raw logs, MAC addresses, SSIDs or storage identifiers.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::board;
use crate::error::{Error, IoContext, Result, ensure};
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
    drm_render_node_count: usize,
    storage: BTreeMap<String, Storage>,
    sdio_devices: Vec<Sdio>,
    rfkill: Vec<Radio>,
    wireless_interfaces: Vec<Wireless>,
    dns_server_count: usize,
    ipv6_address_count: usize,
    physical_graphics_test: &'static str,
    physical_boot_test: &'static str,
    physical_wifi_test: &'static str,
}

#[derive(Debug, Serialize)]
struct Storage {
    sectors: Option<u64>,
    removable: Option<bool>,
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
    ]
    .into_iter()
    .map(|name| (name.into(), root.join("sys/module").join(name).is_dir()))
    .collect();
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
    let ipv6_address_count = optional(&root.join("proc/net/if_inet6"))?
        .as_deref()
        .unwrap_or("")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    Ok(Report {
        report_version: 3,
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
        drm_render_node_count,
        storage,
        sdio_devices,
        rfkill,
        wireless_interfaces,
        dns_server_count,
        ipv6_address_count,
        physical_graphics_test: "not-run",
        physical_boot_test: "not-run",
        physical_wifi_test: "not-run",
    })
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
    use std::os::unix::fs::symlink;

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
            ("proc/net/if_inet6", "PRIVATE-IP\n"),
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
        assert_eq!(report.dns_server_count, 1);
        assert_eq!(report.ipv6_address_count, 1);
        assert_eq!(
            report.packages["firmware-mediatek"].as_deref(),
            Some("20260916-1~bpo13+1")
        );
        let json = crate::repo::to_json(&report)?;
        assert!(!json.contains("PRIVATE"));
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
        put(
            dir.path(),
            "proc/device-tree/compatible",
            "google,steelix\0mediatek,mt8186\0",
        )?;
        assert_eq!(collect(dir.path(), "tty")?.board, "mt8186-unconfirmed");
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
