//! Verified boot's non-volatile settings (`nvdata`), which ARM Chromebooks
//! keep in the RW_NVRAM flash region. The region is a log: each change
//! appends a 16-byte record after the last one, and the firmware uses the
//! last record before the erased (all 0xff) space. When the log is full it
//! is erased and starts again. This follows vboot_reference's
//! `vb2_read_nv_storage_flashrom` and `vb2_write_nv_storage_flashrom`.
//!
//! Only the developer-mode boot byte is changed; every other byte of the
//! record is copied. A record the firmware rejects (bad CRC) only resets
//! these settings to their defaults.

use tillyos::error::{Error, Result};

/// Version 1 records, which Magneton's firmware writes. Version 2 (64-byte)
/// records are refused rather than guessed at.
pub(crate) const RECORD_LEN: usize = 16;
pub(crate) type Record = [u8; RECORD_LEN];

const HEADER: usize = 0;
const HEADER_SIGNATURE_MASK: u8 = 0xc3;
const HEADER_SIGNATURE_V1: u8 = 0x40;

/// `VB2_NV_OFFS_DEV` and its fields.
const DEV: usize = 4;
const DEV_EXTERNAL: u8 = 0x01;
const DEV_DEFAULT_BOOT_MASK: u8 = 0x30;
const DEV_DEFAULT_BOOT_SHIFT: u8 = 4;
const DEFAULT_BOOT_INTERNAL: u8 = 0;
const DEFAULT_BOOT_EXTERNAL: u8 = 2;

/// What the developer-mode screen starts when its delay runs out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefaultBoot {
    Internal,
    External,
    /// The alternate bootloader, which Magneton's firmware does not have.
    AltFirmware,
}

/// The developer-mode boot settings in one record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BootSettings {
    /// USB drives and SD cards may be started (Ctrl+U, or the boot menu).
    pub(crate) external_boot: bool,
    pub(crate) default_boot: DefaultBoot,
}

/// The record in use: the last one before the erased space, with its index.
pub(crate) fn current(region: &[u8]) -> Result<(usize, Record)> {
    let mut records = region.chunks_exact(RECORD_LEN);
    let used = records
        .by_ref()
        .take_while(|record| !is_erased(record))
        .count();
    if !records.all(is_erased) || !is_erased(records.remainder()) {
        return Err(Error::invalid(
            "the firmware boot settings log has unexpected data after its end",
        ));
    }
    let index = used
        .checked_sub(1)
        .ok_or_else(|| Error::invalid("the firmware has not written its boot settings yet"))?;
    let mut record = [0u8; RECORD_LEN];
    record.copy_from_slice(&region[index * RECORD_LEN..(index + 1) * RECORD_LEN]);
    check(&record)?;
    Ok((index, record))
}

pub(crate) fn boot_settings(record: &Record) -> BootSettings {
    let dev = record[DEV];
    BootSettings {
        external_boot: dev & DEV_EXTERNAL != 0,
        default_boot: match (dev & DEV_DEFAULT_BOOT_MASK) >> DEV_DEFAULT_BOOT_SHIFT {
            DEFAULT_BOOT_EXTERNAL => DefaultBoot::External,
            DEFAULT_BOOT_INTERNAL => DefaultBoot::Internal,
            // vboot reads 1 and the unused 3 as the alternate bootloader.
            _ => DefaultBoot::AltFirmware,
        },
    }
}

/// `record` with new boot settings and a new CRC.
pub(crate) fn with_boot_settings(record: &Record, settings: BootSettings) -> Record {
    let mut new = *record;
    let mut dev = new[DEV] & !DEV_EXTERNAL;
    if settings.external_boot {
        dev |= DEV_EXTERNAL;
    }
    let default = match settings.default_boot {
        DefaultBoot::Internal => DEFAULT_BOOT_INTERNAL,
        DefaultBoot::External => DEFAULT_BOOT_EXTERNAL,
        // Preserve the firmware's encoding when changing only external boot.
        DefaultBoot::AltFirmware => (new[DEV] & DEV_DEFAULT_BOOT_MASK) >> DEV_DEFAULT_BOOT_SHIFT,
    };
    dev = (dev & !DEV_DEFAULT_BOOT_MASK) | (default << DEV_DEFAULT_BOOT_SHIFT);
    new[DEV] = dev;
    new[RECORD_LEN - 1] = crc8(&new[..RECORD_LEN - 1]);
    new
}

/// The region with `record` appended after the current one, or alone at the
/// start of an erased region when the log is full. `None` when `record` is
/// already current, so nothing needs writing.
pub(crate) fn append(region: &[u8], record: &Record) -> Result<Option<Vec<u8>>> {
    let (index, current) = current(region)?;
    if &current == record {
        return Ok(None);
    }
    let next = index + 1;
    let mut new = region.to_vec();
    if (next + 1) * RECORD_LEN <= region.len() {
        new[next * RECORD_LEN..(next + 1) * RECORD_LEN].copy_from_slice(record);
    } else {
        new.fill(0xff);
        new[..RECORD_LEN].copy_from_slice(record);
    }
    Ok(Some(new))
}

fn is_erased(record: &[u8]) -> bool {
    record.iter().all(|&byte| byte == 0xff)
}

fn check(record: &Record) -> Result<()> {
    if record[HEADER] & HEADER_SIGNATURE_MASK != HEADER_SIGNATURE_V1 {
        return Err(Error::invalid(format!(
            "the firmware's boot settings are in a format TillyOS does not know (header {:#04x})",
            record[HEADER]
        )));
    }
    if crc8(&record[..RECORD_LEN - 1]) != record[RECORD_LEN - 1] {
        return Err(Error::invalid(
            "the firmware's boot settings fail their checksum",
        ));
    }
    Ok(())
}

/// vboot's CRC-8 (polynomial x^8 + x^2 + x + 1).
fn crc8(data: &[u8]) -> u8 {
    let mut crc: u16 = 0;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc ^= 0x1070 << 3;
            }
            crc <<= 1;
        }
    }
    (crc >> 8) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The last record Magneton's firmware wrote on 2026-12-03: USB boot on,
    /// internal storage by default.
    const MAGNETON: Record = [
        0x60, 0x10, 0x00, 0x00, 0x01, 0x02, 0x00, 0x00, 0x10, 0xfe, 0xff, 0x00, 0x00, 0xff, 0xff,
        0xbc,
    ];
    /// An earlier record from the same log.
    const MAGNETON_EARLIER: Record = [
        0x60, 0x10, 0x00, 0x00, 0x01, 0x02, 0x00, 0x22, 0x10, 0xfe, 0xff, 0x00, 0x00, 0xff, 0xff,
        0xf4,
    ];

    fn log(records: &[Record], len: usize) -> Vec<u8> {
        let mut region = vec![0xff; len];
        for (index, record) in records.iter().enumerate() {
            region[index * RECORD_LEN..(index + 1) * RECORD_LEN].copy_from_slice(record);
        }
        region
    }

    #[test]
    fn crc_matches_the_firmware() {
        assert_eq!(crc8(&MAGNETON[..15]), MAGNETON[15]);
        assert_eq!(crc8(&MAGNETON_EARLIER[..15]), MAGNETON_EARLIER[15]);
    }

    #[test]
    fn reads_the_last_record() -> Result<()> {
        let region = log(&[MAGNETON_EARLIER, MAGNETON], 256);
        assert_eq!(current(&region)?, (1, MAGNETON));
        assert_eq!(
            boot_settings(&MAGNETON),
            BootSettings {
                external_boot: true,
                default_boot: DefaultBoot::Internal
            }
        );
        Ok(())
    }

    #[test]
    fn refuses_bad_or_missing_records() {
        assert!(current(&[0xff; 64]).is_err());
        let mut bad = MAGNETON;
        bad[15] ^= 1;
        assert!(current(&log(&[bad], 64)).is_err());
        let mut v2 = MAGNETON;
        v2[0] = 0x03;
        v2[15] = crc8(&v2[..15]);
        assert!(current(&log(&[v2], 64)).is_err());
        let mut gap = log(&[MAGNETON], 64);
        gap[32..48].copy_from_slice(&MAGNETON_EARLIER);
        assert!(current(&gap).is_err());
    }

    #[test]
    fn changes_only_the_boot_byte() -> Result<()> {
        let settings = BootSettings {
            external_boot: true,
            default_boot: DefaultBoot::External,
        };
        let new = with_boot_settings(&MAGNETON, settings);
        assert_eq!(new[DEV], 0x21);
        assert_eq!(new[..DEV], MAGNETON[..DEV]);
        assert_eq!(new[DEV + 1..15], MAGNETON[DEV + 1..15]);
        assert_eq!(boot_settings(&new), settings);
        // The new record passes the same checks the firmware makes.
        assert_eq!(current(&log(&[new], 64))?.1, new);
        Ok(())
    }

    #[test]
    fn preserves_alternate_bootloader_encoding() {
        let mut record = MAGNETON;
        record[DEV] = 0x30;
        record[15] = crc8(&record[..15]);
        let settings = BootSettings {
            external_boot: true,
            ..boot_settings(&record)
        };
        assert_eq!(with_boot_settings(&record, settings)[DEV], 0x31);
    }

    #[test]
    fn appends_after_the_current_record() -> Result<()> {
        let region = log(&[MAGNETON_EARLIER, MAGNETON], 64);
        let off = with_boot_settings(
            &MAGNETON,
            BootSettings {
                external_boot: false,
                default_boot: DefaultBoot::Internal,
            },
        );
        let new = append(&region, &off)?.ok_or_else(|| Error::invalid("nothing appended"))?;
        assert_eq!(new[..32], region[..32]);
        assert_eq!(current(&new)?, (2, off));
        // Nothing to write when the record is already current.
        assert_eq!(append(&new, &off)?, None);
        Ok(())
    }

    #[test]
    fn starts_again_when_full() -> Result<()> {
        let region = log(
            &[
                MAGNETON_EARLIER,
                MAGNETON_EARLIER,
                MAGNETON_EARLIER,
                MAGNETON,
            ],
            64,
        );
        let new = append(&region, &MAGNETON_EARLIER)?
            .ok_or_else(|| Error::invalid("nothing appended"))?;
        assert_eq!(current(&new)?, (0, MAGNETON_EARLIER));
        assert!(new[RECORD_LEN..].iter().all(|&byte| byte == 0xff));
        Ok(())
    }
}
