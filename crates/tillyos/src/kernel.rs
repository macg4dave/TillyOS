//! Inspection of a signed ChromeOS kernel partition image (regular file).

use std::collections::BTreeSet;
use std::path::Path;

use crate::board;
use crate::error::{Error, Result, ensure};
use crate::fdt::Fdt;
use crate::fsutil::{TempDir, read, write};
use crate::process::Cmd;

const DEVKEYS: &str = "/usr/share/vboot/devkeys/";

pub struct KernelReport {
    /// Signed kernel command line.
    pub cmdline: String,
    /// The FIT payload.
    pub fit: Fdt,
    pub magneton_dtbs: Vec<String>,
}

/// Verify the developer-key signature, require an ARM64 FIT with all three
/// Magneton DTBs, and write `kernel-verification.txt` and `fit-description.txt`.
pub fn inspect(packed: &Path, reports: &Path) -> Result<KernelReport> {
    std::fs::create_dir_all(reports).map_err(|source| Error::Io {
        path: reports.to_path_buf(),
        source,
    })?;
    let verification = Cmd::new("vbutil_kernel")
        .arg("--verify")
        .arg(packed)
        .args([
            "--signpubkey",
            &format!("{DEVKEYS}kernel_subkey.vbpubk"),
            "--verbose",
        ])
        .text()?;
    write(&reports.join("kernel-verification.txt"), &verification)?;
    let cmdline = signed_cmdline(&verification)?;

    let work = TempDir::new("tillyos-kernel-")?;
    let itb = work.path().join("kernel.itb");
    Cmd::new("vbutil_kernel")
        .arg("--get-vmlinuz")
        .arg(packed)
        .arg("--vmlinuz-out")
        .arg(&itb)
        .run()?;
    Cmd::new("dumpimage")
        .arg("-l")
        .arg(&itb)
        .stdout_to(&reports.join("fit-description.txt"))?;
    let fit = Fdt::parse(&read(&itb)?)?;
    ensure(
        fit.require("/images/kernel-1")?.prop_str("arch") == Some("arm64"),
        || "FIT kernel is not arm64".into(),
    )?;
    let magneton_dtbs = magneton_dtbs(&fit)?;
    Ok(KernelReport {
        cmdline,
        fit,
        magneton_dtbs,
    })
}

/// Embedded Magneton DTB descriptions, each checked by its root compatible.
fn magneton_dtbs(fit: &Fdt) -> Result<Vec<String>> {
    let configurations = fit.require("/configurations")?;
    let mut found = Vec::new();
    let mut missing_skus: BTreeSet<_> = board::magneton_compatibles()
        .filter(|compatible| compatible.starts_with("google,steelix-sku"))
        .collect();
    for image in &fit.require("/images")?.children {
        let Some(description) = image.prop_str("description") else {
            continue;
        };
        if !(image.name.starts_with("fdt-") && description.starts_with("mt8186-corsola-magneton-"))
        {
            continue;
        }
        let mut configs = configurations
            .children
            .iter()
            .filter(|config| config.prop_str("description") == Some(description));
        ensure(
            configs.next().and_then(|config| config.prop_str("fdt")) == Some(image.name.as_str())
                && configs.next().is_none(),
            || {
                format!(
                    "{description}: expected one FIT configuration referencing {}",
                    image.name
                )
            },
        )?;
        let data = image
            .prop("data")
            .ok_or_else(|| Error::invalid(format!("{description}: DTB data missing")))?;
        let dtb = Fdt::parse(data)?;
        let compatibles = dtb.root.prop_strings("compatible");
        ensure(board::is_magneton(compatibles.iter().copied()), || {
            format!("{description} does not declare a Magneton compatible")
        })?;
        for compatible in compatibles {
            missing_skus.remove(compatible);
        }
        found.push(description.to_owned());
    }
    ensure(found.len() == 3, || {
        format!("expected 3 Magneton DTBs, found {}", found.len())
    })?;
    ensure(missing_skus.is_empty(), || {
        format!(
            "Magneton DTBs do not cover: {}",
            missing_skus.into_iter().collect::<Vec<_>>().join(", ")
        )
    })?;
    Ok(found)
}

/// The command line printed after `Config:` by `vbutil_kernel --verify --verbose`.
pub fn signed_cmdline(verification: &str) -> Result<String> {
    let mut lines = verification.lines();
    lines
        .by_ref()
        .find(|line| line.trim() == "Config:")
        .ok_or_else(|| Error::invalid("signed kernel has no command line"))?;
    let cmdline = lines.next().unwrap_or_default().trim();
    ensure(!cmdline.is_empty(), || {
        "signed kernel command line is empty".into()
    })?;
    Ok(cmdline.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fdt::Node;

    fn magneton_fit() -> Result<Fdt> {
        let mut fit = Fdt {
            boot_cpuid: 0,
            reservations: vec![],
            root: Node::default(),
        };
        let mut images = Node {
            name: "images".into(),
            ..Node::default()
        };
        let mut configurations = Node {
            name: "configurations".into(),
            ..Node::default()
        };
        for (sku, pair) in [(393216, 393219), (393217, 393220), (393218, 393221)] {
            let mut root = Node::default();
            root.set_prop(
                "compatible",
                format!("google,steelix-sku{sku}\0google,steelix-sku{pair}\0").into_bytes(),
            );
            let mut image = Node {
                name: format!("fdt-{sku}"),
                ..Node::default()
            };
            let description = format!("mt8186-corsola-magneton-sku{sku}\0").into_bytes();
            image.set_prop("description", description.clone());
            image.set_prop(
                "data",
                Fdt {
                    boot_cpuid: 0,
                    reservations: vec![],
                    root,
                }
                .to_bytes()?,
            );
            let mut config = Node {
                name: format!("conf-{sku}"),
                ..Node::default()
            };
            config.set_prop("description", description);
            config.set_prop("fdt", format!("{}\0", image.name).into_bytes());
            images.children.push(image);
            configurations.children.push(config);
        }
        fit.root.children.push(images);
        fit.root.children.push(configurations);
        Ok(fit)
    }

    #[test]
    fn magneton_configurations_must_reference_the_matching_dtb() -> Result<()> {
        let mut fit = magneton_fit()?;
        assert_eq!(magneton_dtbs(&fit)?.len(), 3);
        fit.node_mut("/configurations/conf-393217")
            .ok_or_else(|| Error::invalid("fixture missing configuration"))?
            .set_prop("fdt", b"fdt-393216\0".to_vec());
        assert!(magneton_dtbs(&fit).is_err());
        Ok(())
    }

    #[test]
    fn magneton_dtb_count_does_not_substitute_for_sku_coverage() -> Result<()> {
        let mut fit = magneton_fit()?;
        assert_eq!(magneton_dtbs(&fit)?.len(), 3);
        let images = fit
            .node_mut("/images")
            .ok_or_else(|| Error::invalid("fixture missing images"))?;
        let duplicate = images.children[0]
            .prop("data")
            .ok_or_else(|| Error::invalid("fixture missing DTB"))?
            .to_vec();
        images.children[2].set_prop("data", duplicate);
        assert!(magneton_dtbs(&fit).is_err());
        Ok(())
    }

    #[test]
    fn cmdline_is_taken_from_verbose_verification() -> Result<()> {
        // Format of vboot-kernel-utils in Debian trixie.
        let text = "Preamble:\n  Size:  0xfb48\nBody verification succeeded.\nConfig:\n\
                    console=tty0 kern_guid=%U --- quiet\n";
        assert_eq!(signed_cmdline(text)?, "console=tty0 kern_guid=%U --- quiet");
        assert!(signed_cmdline("no config here").is_err());
        assert!(signed_cmdline("Config:\n\n").is_err());
        Ok(())
    }
}
