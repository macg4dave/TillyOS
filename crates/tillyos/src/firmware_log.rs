//! Facts derived from the coreboot memory console (`/sys/firmware/log`).
//!
//! On Magneton the console survives warm and EC-initiated resets, so it holds
//! the tail of earlier boots as well as the current one, including MediaTek
//! TF-A's system-suspend and wake messages. Linux's own log of a failed resume
//! is lost on reset; this is the evidence that remains. Only a few validated
//! tokens are reported, never raw log text.

use serde::Serialize;

use crate::error::{Error, Result, ensure};

/// coreboot's first banner of every boot: "coreboot-<version> <date>
/// bootblock starting (log level: N)...".
const BOOT_BANNER: &str = " bootblock starting ";
/// Printed by depthcharge immediately before handing over to Linux.
const KERNEL_HANDOVER: &str = "jumping to kernel";
/// Printed by MediaTek TF-A after each system suspend, when the SPM wakes.
const FIRMWARE_WAKE: &str = "wake up by ";
const RESET_CAUSE: &str = "WDT: Last reset was ";
const BOOT_MODE: &str = "boot_mode=`";
const GBB_FLAGS: &str = "GBB flags are 0x";

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct FirmwareLog {
    /// Boot records the console still holds (the oldest may be partial).
    pub boot_records: usize,
    pub previous_boot: Option<BootRecord>,
    pub current_boot: Option<BootRecord>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct BootRecord {
    /// False when the console overflowed before this record's banner.
    pub complete: bool,
    /// MediaTek watchdog status at boot, e.g. "cold-boot" or "hw-watchdog".
    /// An EC-requested AP reset also reads "cold-boot".
    pub reset_cause: Option<String>,
    pub boot_mode: Option<String>,
    pub gbb_flags: Option<String>,
    pub reached_kernel: bool,
    /// System suspends that TF-A woke from during this boot. A wake proves
    /// the firmware resumed, not that Linux did.
    pub firmware_wake_count: usize,
    pub last_wake_source: Option<String>,
}

pub fn parse(text: &str) -> Result<FirmwareLog> {
    let mut boot_records = 0;
    let mut previous_boot = None;
    let mut current_boot: Option<BootRecord> = None;
    for line in text.lines() {
        // coreboot prefixes each console line with a log-level marker byte.
        let line = line
            .trim_start_matches(|c: char| c.is_ascii_control())
            .trim_end();
        if line.starts_with("coreboot-") && line.contains(BOOT_BANNER) {
            let finished_boot = current_boot.replace(BootRecord {
                complete: true,
                ..BootRecord::default()
            });
            if let Some(record) = finished_boot {
                previous_boot = Some(record);
                boot_records += 1;
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let record = current_boot.get_or_insert_with(BootRecord::default);
        if let Some(cause) = after(line, RESET_CAUSE) {
            record.reset_cause = Some(token(&cause.to_ascii_lowercase().replace(' ', "-"))?);
        } else if let Some(mode) = after(line, BOOT_MODE) {
            let mode = mode
                .split_once('`')
                .ok_or_else(|| Error::invalid("unterminated firmware boot mode"))?
                .0;
            record.boot_mode = Some(token(mode)?);
        } else if let Some(flags) = after(line, GBB_FLAGS) {
            let value = u32::from_str_radix(flags, 16)
                .map_err(|_| Error::invalid("invalid GBB flags in firmware log"))?;
            record.gbb_flags = Some(format!("0x{value:08x}"));
        } else if line.contains(KERNEL_HANDOVER) {
            record.reached_kernel = true;
        } else if let Some(source) = after(line, FIRMWARE_WAKE) {
            let source = source.split(',').next().unwrap_or_default();
            record.last_wake_source = Some(token(source)?);
            record.firmware_wake_count += 1;
        }
    }
    Ok(FirmwareLog {
        boot_records: boot_records + usize::from(current_boot.is_some()),
        previous_boot,
        current_boot,
    })
}

fn after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    line.split_once(marker).map(|(_, rest)| rest.trim())
}

fn token(value: &str) -> Result<String> {
    ensure(
        !value.is_empty()
            && value.len() <= 64
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)),
        || "invalid token in firmware log".into(),
    )?;
    Ok(value.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANNER: &str = "\u{15}coreboot-v1.9308_26_0.0.22-29259-gde67478309 Fri Jun  9 03:24:50 UTC 2023 bootblock starting (log level: 8)...";

    /// Shape of the 2026-12-02 Magneton console: a truncated record, a boot
    /// that suspended, woke and then reset, and the current boot.
    fn magneton_console() -> String {
        [
            "TPM: Digest of `VBOOT: GBB HWID` to PCR 1 measured",
            "VB2:vb2api_get_fw_boot_info() boot_mode=`Developer`",
            "jumping to kernel",
            "",
            BANNER,
            "WDT: Status = 0x0",
            "\u{16}WDT: Last reset was cold boot",
            "VB2:vb2api_get_fw_boot_info() boot_mode=`Developer`",
            "vb2api_kernel_phase2: GBB flags are 0x0",
            "jumping to kernel",
            "INFO:    suspend: dram total blocked = 0x0000000e",
            "INFO:    wake up by R12_EINT_EVENT_B, timer_out = 0",
            "",
            BANNER,
            "WDT: Last reset was cold boot\r",
            "VB2:vb2api_get_fw_boot_info() boot_mode=`Developer`",
            "vb2api_kernel_phase2: GBB flags are 0x19",
            "jumping to kernel",
        ]
        .join("\n")
    }

    #[test]
    fn wake_before_reset_is_attributed_to_the_previous_boot() -> Result<()> {
        let log = parse(&magneton_console())?;
        assert_eq!(log.boot_records, 3);
        let previous = log
            .previous_boot
            .ok_or_else(|| Error::invalid("previous"))?;
        assert!(previous.complete && previous.reached_kernel);
        assert_eq!(previous.firmware_wake_count, 1);
        assert_eq!(
            previous.last_wake_source.as_deref(),
            Some("R12_EINT_EVENT_B")
        );
        assert_eq!(previous.gbb_flags.as_deref(), Some("0x00000000"));
        let current = log.current_boot.ok_or_else(|| Error::invalid("current"))?;
        assert_eq!(current.reset_cause.as_deref(), Some("cold-boot"));
        assert_eq!(current.boot_mode.as_deref(), Some("Developer"));
        assert_eq!(current.gbb_flags.as_deref(), Some("0x00000019"));
        assert_eq!(
            (current.firmware_wake_count, current.last_wake_source),
            (0, None)
        );
        Ok(())
    }

    #[test]
    fn truncated_and_empty_consoles_are_not_overstated() -> Result<()> {
        assert_eq!(parse("")?, FirmwareLog::default());
        let partial = parse("INFO:    wake up by R12_PCM_TIMER, timer_out = 1\n")?;
        assert_eq!(partial.boot_records, 1);
        assert!(partial.previous_boot.is_none());
        let only = partial
            .current_boot
            .ok_or_else(|| Error::invalid("current"))?;
        assert!(!only.complete && !only.reached_kernel);
        assert_eq!(only.firmware_wake_count, 1);
        Ok(())
    }

    #[test]
    fn malformed_firmware_tokens_are_rejected() {
        for line in [
            "INFO:    wake up by , timer_out = 0",
            "INFO:    wake up by R12 EINT; rm -rf, timer_out = 0",
            "vb2api_kernel_phase2: GBB flags are 0xzz",
            "vb2api_kernel_phase2: GBB flags are 0x100000000",
            "VB2:vb2api_get_fw_boot_info() boot_mode=`Developer",
            "WDT: Last reset was <unknown>",
        ] {
            assert!(parse(line).is_err(), "accepted {line}");
        }
    }
}
