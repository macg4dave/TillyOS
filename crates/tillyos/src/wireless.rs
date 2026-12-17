//! Offline Magneton wireless prerequisites. This never loads a host module.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Component, Path};

use serde::Serialize;

use crate::error::{Error, IoContext, Result, ensure};
use crate::fdt::Fdt;
use crate::fsutil::{TempDir, write};
use crate::newc::Entry;
use crate::process::Cmd;

// Driver-supported ID from Linux mt7921/sdio.c, not a physical inventory result.
const SDIO_ALIAS: &str = "sdio:c00v037Ad7901";
const SDIO_HOST: &str = "/soc/mmc@11240000";
// The reset core's device for a consumer's `reset-gpios` (reset-gpio.ko's
// modinfo alias in Debian 7.3.4). Missing driver: wifi-pwrseq defers forever
// and d-i reports no network card (Magneton diagnostic log, 2026-12-02).
const RESET_GPIO_ALIAS: &str = "auxiliary:reset.gpio";

#[derive(Serialize)]
pub struct Report {
    driver_supported_alias: &'static str,
    power_sequence_reset: &'static str,
    module_dependencies: BTreeMap<String, Vec<String>>,
    device_trees_checked: usize,
    regulatory_database: &'static str,
    authentication: &'static str,
    physical_device_identifiers: &'static str,
    physical_wifi: &'static str,
}

/// Require the SDIO driver, not just another MT7921 PCI/USB variant. Use kmod
/// to resolve aliases and dependencies against the image's own indexes with
/// empty host configuration and --show-depends (no insertion, even as root).
pub fn check(
    entries: &BTreeMap<String, Entry>,
    abi: &str,
    fit: &Fdt,
    check_dvd_authentication: impl FnOnce() -> Result<()>,
) -> Result<Report> {
    let authentication = prerequisites(entries, abi, check_dvd_authentication)?;
    let mut device_trees_checked = 0;
    for image in &fit.require("/images")?.children {
        if image
            .prop_str("description")
            .is_some_and(|s| s.starts_with("mt8186-corsola-magneton-"))
        {
            let data = image
                .prop("data")
                .ok_or_else(|| Error::invalid("Magneton DTB data missing"))?;
            check_device_tree(&Fdt::parse(data)?)?;
            device_trees_checked += 1;
        }
    }
    ensure(device_trees_checked == 3, || {
        "wireless audit requires three Magneton DTBs".into()
    })?;

    let work = TempDir::new("tillyos-wireless-")?;
    let prefix = format!("usr/lib/modules/{abi}/");
    for (name, entry) in entries
        .iter()
        .filter(|(name, entry)| name.starts_with(&prefix) && entry.is_regular_file())
    {
        ensure(
            Path::new(name)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
            || format!("unsafe module path {name}"),
        )?;
        let target = work.path().join(name);
        let parent = target
            .parent()
            .ok_or_else(|| Error::invalid("module path has no parent"))?;
        fs::create_dir_all(parent).at(parent)?;
        write(&target, &entry.data)?;
    }
    let lib = work.path().join("lib");
    symlink("usr/lib", &lib).at(&lib)?;
    let kmod = || {
        Cmd::new("modprobe")
            .args(["-C", "/dev/null", "-d"])
            .arg(work.path())
            .args(["-S", abi])
    };
    for (alias, module, purpose) in [
        (SDIO_ALIAS, "mt7921s", "the MT7921S SDIO driver"),
        (
            RESET_GPIO_ALIAS,
            "reset_gpio",
            "the wifi-pwrseq reset-gpios provider",
        ),
    ] {
        let resolved = kmod().args(["--resolve-alias", alias]).text()?;
        ensure(resolved.lines().any(|line| line.trim() == module), || {
            format!("installer alias index cannot bind {purpose} ({alias})")
        })?;
    }
    let mut module_dependencies = BTreeMap::new();
    for module in ["mt7921s", "mtk-sd", "reset-gpio"] {
        let output = kmod().args(["--show-depends", module]).text()?;
        let dependencies = check_dependency_output(&output, work.path(), entries)?;
        ensure(!dependencies.is_empty(), || {
            format!("empty dependency chain for {module}")
        })?;
        module_dependencies.insert(module.to_owned(), dependencies);
    }
    Ok(Report {
        driver_supported_alias: SDIO_ALIAS,
        power_sequence_reset: "wifi-pwrseq reset-gpios bound by reset-gpio (auxiliary:reset.gpio)",
        module_dependencies,
        device_trees_checked,
        regulatory_database: "regulatory.db and signature present",
        authentication,
        physical_device_identifiers: "NOT COLLECTED: driver alias is not hardware evidence",
        physical_wifi: "NOT RUN: SDIO enumeration, RFKill, scan and connection require Magneton",
    })
}

fn prerequisites(
    entries: &BTreeMap<String, Entry>,
    abi: &str,
    check_dvd_authentication: impl FnOnce() -> Result<()>,
) -> Result<&'static str> {
    let tree = format!("usr/lib/modules/{abi}/");
    for module in ["mt7921s.ko.xz", "mtk-sd.ko.xz", "reset-gpio.ko.xz"] {
        ensure(
            entries.iter().any(|(name, entry)| {
                name.starts_with(&tree)
                    && name.ends_with(&format!("/{module}"))
                    && !entry.data.is_empty()
                    && entry.is_regular_file()
            }),
            || format!("Magneton wireless requires {module} in the {abi} module tree"),
        )?;
    }
    for name in [
        "usr/lib/firmware/regulatory.db",
        "usr/lib/firmware/regulatory.db.p7s",
    ] {
        let entry = entries
            .get(name)
            .ok_or_else(|| Error::invalid(format!("wireless prerequisite missing: {name}")))?;
        ensure(!entry.data.is_empty() && entry.is_regular_file(), || {
            format!("wireless prerequisite is not a populated regular file: {name}")
        })?;
    }
    // Standard media install without a network: netcfg only asks for the
    // hostname. Diagnostic media turn it on for their SSH console.
    if !preseed_enables_network(entries) {
        return Ok("not used: these media install without a network (netcfg/enable false)");
    }
    if let Some(entry) = entries.get("usr/sbin/wpa_supplicant") {
        ensure(
            entry.is_regular_file() && !entry.data.is_empty() && entry.mode & 0o111 != 0,
            || "initrd wpa_supplicant must be a populated executable file".into(),
        )?;
        return Ok("Debian wpa_supplicant executable present in initrd");
    }
    // netcfg offers WPA (and so DHCP over Wi-Fi) only when wpa_supplicant is
    // installed; without it, it asks for a WEP key alone. On the DVD, anna
    // must be told to load it (Magneton test, 2026-12-04).
    ensure(preseed_loads_wpa(entries), || {
        "preseed.cfg anna/choose_modules must load wpasupplicant-udeb from the DVD".into()
    })?;
    check_dvd_authentication()?;
    Ok("Debian wpa_supplicant from the pinned DVD udeb, loaded by anna/choose_modules")
}

fn preseed_lines(entries: &BTreeMap<String, Entry>) -> Vec<String> {
    entries.get("preseed.cfg").map_or_else(Vec::new, |entry| {
        String::from_utf8_lossy(&entry.data)
            .lines()
            .map(str::to_owned)
            .collect()
    })
}

/// Whether d-i configures a network: unless the preseed turns netcfg off.
fn preseed_enables_network(entries: &BTreeMap<String, Entry>) -> bool {
    !preseed_lines(entries).iter().any(|line| {
        line.split_whitespace().collect::<Vec<_>>() == ["d-i", "netcfg/enable", "boolean", "false"]
    })
}

fn preseed_loads_wpa(entries: &BTreeMap<String, Entry>) -> bool {
    preseed_lines(entries).iter().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next() == Some("d-i")
            && fields.next() == Some("anna/choose_modules")
            && fields.next() == Some("string")
            && fields
                .flat_map(|f| f.split(','))
                .any(|module| module.trim() == "wpasupplicant-udeb")
    })
}

fn check_dependency_output(
    output: &str,
    root: &Path,
    entries: &BTreeMap<String, Entry>,
) -> Result<Vec<String>> {
    let mut dependencies = Vec::new();
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        let mut fields = line.split_whitespace();
        let action = fields.next().unwrap_or("");
        let name = fields
            .next()
            .ok_or_else(|| Error::invalid("malformed kmod dependency output"))?;
        match action {
            "builtin" => dependencies.push(format!("builtin {name}")),
            "insmod" => {
                let relative = Path::new(name)
                    .strip_prefix(root)
                    .map_err(|_| Error::invalid("kmod dependency escaped the image root"))?;
                ensure(
                    relative
                        .components()
                        .all(|c| matches!(c, Component::Normal(_))),
                    || "unsafe kmod dependency path".into(),
                )?;
                let path = format!("usr/{}", relative.display());
                ensure(
                    entries
                        .get(&path)
                        .is_some_and(|entry| !entry.data.is_empty() && entry.is_regular_file()),
                    || format!("wireless module dependency missing from initrd: {path}"),
                )?;
                dependencies.push(path);
            }
            _ => {
                return Err(Error::invalid(format!(
                    "unexpected kmod dependency action {action}"
                )));
            }
        }
    }
    Ok(dependencies)
}

fn check_device_tree(tree: &Fdt) -> Result<()> {
    for path in ["/", "/soc", SDIO_HOST, "/wifi-pwrseq"] {
        let node = tree.require(path)?;
        ensure(
            node.prop_str("status")
                .is_none_or(|s| matches!(s, "ok" | "okay")),
            || format!("wireless DT node disabled: {path}"),
        )?;
    }
    let host = tree.require(SDIO_HOST)?;
    ensure(
        host.prop_strings("compatible")
            .contains(&"mediatek,mt8186-mmc")
            && host.prop("cap-sdio-irq").is_some()
            && host.prop("bus-width") == Some(4u32.to_be_bytes().as_slice()),
        || "Magneton DT lacks its four-bit SDIO host/interrupt support".into(),
    )?;
    let power = tree.require("/wifi-pwrseq")?;
    ensure(
        power
            .prop_strings("compatible")
            .contains(&"mmc-pwrseq-simple")
            && power
                .prop("phandle")
                .is_some_and(|handle| handle.len() == 4 && host.prop("mmc-pwrseq") == Some(handle)),
        || "Magneton SDIO host is not linked to its power sequence".into(),
    )?;
    // The audit requires reset-gpio because of exactly this binding; another
    // reset provider would need its own driver check.
    ensure(
        power.prop("reset-gpios").is_some_and(|v| !v.is_empty()) && power.prop("resets").is_none(),
        || "wifi-pwrseq no longer uses reset-gpios; review the reset-gpio requirement".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fdt::Node;

    fn entry(data: &[u8]) -> Entry {
        Entry {
            mode: 0o100755,
            data: data.to_vec(),
        }
    }
    fn fixture() -> BTreeMap<String, Entry> {
        [
            "usr/lib/modules/test/kernel/mt7921s.ko.xz",
            "usr/lib/modules/test/kernel/mtk-sd.ko.xz",
            "usr/lib/modules/test/kernel/drivers/reset/reset-gpio.ko.xz",
            "usr/lib/firmware/regulatory.db",
            "usr/lib/firmware/regulatory.db.p7s",
            "usr/sbin/wpa_supplicant",
        ]
        .into_iter()
        .map(|name| (name.into(), entry(b"fixture")))
        .collect()
    }

    #[test]
    fn sdio_driver_regulatory_data_and_wpa_cannot_disappear() -> Result<()> {
        let no_dvd = || {
            Err(Error::invalid(
                "installer has no DVD authentication package",
            ))
        };
        let all = fixture();
        prerequisites(&all, "test", no_dvd)?;
        for missing in all.keys() {
            let mut entries = all.clone();
            entries.remove(missing);
            assert!(
                prerequisites(&entries, "test", no_dvd).is_err(),
                "accepted missing {missing}"
            );
        }
        assert!(prerequisites(&all, "other-abi", no_dvd).is_err());
        let mut dvd = all.clone();
        dvd.remove("usr/sbin/wpa_supplicant");
        // On the DVD but never loaded: netcfg would offer WEP only.
        dvd.insert(
            "preseed.cfg".into(),
            entry(b"d-i anna/choose_modules string partman-cros, netcfg\n"),
        );
        assert!(prerequisites(&dvd, "test", || Ok(())).is_err());
        dvd.insert(
            "preseed.cfg".into(),
            entry(b"d-i anna/choose_modules string partman-cros, netcfg, wpasupplicant-udeb\n"),
        );
        assert_eq!(
            prerequisites(&dvd, "test", || Ok(()))?,
            "Debian wpa_supplicant from the pinned DVD udeb, loaded by anna/choose_modules"
        );
        // Standard media set up no network, so they need no wpa_supplicant;
        // the driver, firmware and regulatory data are still checked.
        let mut offline = dvd.clone();
        offline.insert(
            "preseed.cfg".into(),
            entry(
                b"d-i netcfg/enable boolean false
d-i anna/choose_modules string netcfg
",
            ),
        );
        assert_eq!(
            prerequisites(&offline, "test", no_dvd)?,
            "not used: these media install without a network (netcfg/enable false)"
        );
        offline.remove("usr/lib/firmware/regulatory.db");
        assert!(prerequisites(&offline, "test", no_dvd).is_err());
        let mut no_exec = all.clone();
        if let Some(wpa) = no_exec.get_mut("usr/sbin/wpa_supplicant") {
            wpa.mode = 0o100644;
        }
        assert!(prerequisites(&no_exec, "test", || Ok(())).is_err());
        let mut pci_only = all.clone();
        pci_only.remove("usr/lib/modules/test/kernel/mt7921s.ko.xz");
        pci_only.insert(
            "usr/lib/modules/test/kernel/mt7921e.ko.xz".into(),
            entry(b"PCI driver"),
        );
        assert!(prerequisites(&pci_only, "test", no_dvd).is_err());
        let mut empty_database = all.clone();
        empty_database.insert("usr/lib/firmware/regulatory.db".into(), entry(b""));
        assert!(prerequisites(&empty_database, "test", no_dvd).is_err());
        Ok(())
    }

    #[test]
    fn kmod_output_must_name_present_image_modules() -> Result<()> {
        let entries = fixture();
        let good = "builtin mmc_core\ninsmod /image/lib/modules/test/kernel/mt7921s.ko.xz\n";
        assert_eq!(
            check_dependency_output(good, Path::new("/image"), &entries)?.len(),
            2
        );
        for bad in [
            "insmod /host/kernel.ko",
            "insmod /image/lib/modules/test/kernel/missing.ko.xz",
            "insmod /image/../host.ko",
            "install dangerous-command",
            "insmod",
        ] {
            assert!(
                check_dependency_output(bad, Path::new("/image"), &entries).is_err(),
                "accepted {bad}"
            );
        }
        Ok(())
    }

    fn device_tree() -> Fdt {
        let mut host = Node {
            name: "mmc@11240000".into(),
            ..Node::default()
        };
        for (name, data) in [
            ("compatible", b"mediatek,mt8186-mmc\0".to_vec()),
            ("cap-sdio-irq", vec![]),
            ("bus-width", 4u32.to_be_bytes().to_vec()),
            ("mmc-pwrseq", 7u32.to_be_bytes().to_vec()),
        ] {
            host.set_prop(name, data);
        }
        let mut power = Node {
            name: "wifi-pwrseq".into(),
            ..Node::default()
        };
        power.set_prop("compatible", b"mmc-pwrseq-simple\0".to_vec());
        power.set_prop("phandle", 7u32.to_be_bytes().to_vec());
        power.set_prop("reset-gpios", [9u32, 54, 1].map(u32::to_be_bytes).concat());
        Fdt {
            boot_cpuid: 0,
            reservations: vec![],
            root: Node {
                children: vec![
                    Node {
                        name: "soc".into(),
                        children: vec![host],
                        ..Node::default()
                    },
                    power,
                ],
                ..Node::default()
            },
        }
    }

    #[test]
    fn disabled_host_missing_interrupt_and_broken_power_link_are_rejected() -> Result<()> {
        check_device_tree(&device_tree())?;
        for path in ["/soc", SDIO_HOST, "/wifi-pwrseq"] {
            let mut tree = device_tree();
            tree.node_mut(path)
                .ok_or_else(|| Error::invalid("fixture node missing"))?
                .set_prop("status", b"disabled\0".to_vec());
            assert!(check_device_tree(&tree).is_err());
        }
        for (property, value) in [
            ("bus-width", 8u32.to_be_bytes().to_vec()),
            ("mmc-pwrseq", 8u32.to_be_bytes().to_vec()),
        ] {
            let mut tree = device_tree();
            tree.node_mut(SDIO_HOST)
                .ok_or_else(|| Error::invalid("fixture host missing"))?
                .set_prop(property, value);
            assert!(check_device_tree(&tree).is_err());
        }
        let mut tree = device_tree();
        tree.node_mut(SDIO_HOST)
            .ok_or_else(|| Error::invalid("fixture host missing"))?
            .props
            .retain(|(name, _)| name != "cap-sdio-irq");
        assert!(check_device_tree(&tree).is_err());
        Ok(())
    }

    #[test]
    fn power_sequence_reset_binding_must_match_the_required_driver() -> Result<()> {
        let mut no_gpio = device_tree();
        no_gpio
            .node_mut("/wifi-pwrseq")
            .ok_or_else(|| Error::invalid("fixture pwrseq missing"))?
            .props
            .retain(|(name, _)| name != "reset-gpios");
        assert!(check_device_tree(&no_gpio).is_err());
        let mut controller = device_tree();
        controller
            .node_mut("/wifi-pwrseq")
            .ok_or_else(|| Error::invalid("fixture pwrseq missing"))?
            .set_prop("resets", 3u32.to_be_bytes().to_vec());
        assert!(check_device_tree(&controller).is_err());
        Ok(())
    }
}
