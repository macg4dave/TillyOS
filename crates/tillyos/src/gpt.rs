//! Read-only GPT verification of a regular image file (both headers and tables).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::error::{Error, IoContext, Result, ensure};

/// ChromeOS kernel partition type GUID, as stored on disk.
pub const CHROMEOS_KERNEL: [u8; 16] = [
    0x5d, 0x2a, 0x3a, 0xfe, 0x32, 0x4f, 0xa7, 0x41, 0xb7, 0x25, 0xac, 0xcc, 0x32, 0x85, 0xa3, 0x09,
];

/// Linux swap partition type GUID (0657FD6D-A4AB-43C4-84E5-0933C84B4F4F), as stored on disk.
pub const LINUX_SWAP: [u8; 16] = [
    0x6d, 0xfd, 0x57, 0x06, 0xab, 0xa4, 0xc4, 0x43, 0x84, 0xe5, 0x09, 0x33, 0xc8, 0x4b, 0x4f, 0x4f,
];

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Partition {
    pub first: u64,
    pub last: u64,
    pub attributes: u64,
    pub type_guid: [u8; 16],
    pub unique_guid: [u8; 16],
}

impl Partition {
    pub fn sectors(&self) -> u64 {
        self.last - self.first + 1
    }
    pub fn is_chromeos_kernel(&self) -> bool {
        self.type_guid == CHROMEOS_KERNEL
    }
    pub fn is_linux_swap(&self) -> bool {
        self.type_guid == LINUX_SWAP
    }
    pub fn priority(&self) -> u64 {
        (self.attributes >> 48) & 0xf
    }
    pub fn tries(&self) -> u64 {
        (self.attributes >> 52) & 0xf
    }
    pub fn successful(&self) -> bool {
        (self.attributes >> 56) & 1 == 1
    }
    /// Lower-case PARTUUID text (GPT mixed-endian GUID layout).
    pub fn partuuid(&self) -> String {
        guid_string(&self.unique_guid)
    }
}

pub fn guid_string(g: &[u8; 16]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g[3],
        g[2],
        g[1],
        g[0],
        g[5],
        g[4],
        g[7],
        g[6],
        g[8],
        g[9],
        g[10],
        g[11],
        g[12],
        g[13],
        g[14],
        g[15]
    )
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    let mut v = [0; 4];
    v.copy_from_slice(&b[at..at + 4]);
    u32::from_le_bytes(v)
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut v = [0; 8];
    v.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(v)
}

fn read_at(file: &mut File, path: &Path, offset: u64, len: usize) -> Result<Vec<u8>> {
    let mut data = vec![0; len];
    file.seek(SeekFrom::Start(offset)).at(path)?;
    file.read_exact(&mut data).at(path)?;
    Ok(data)
}

/// Verify a header's CRC; returns the header size used.
fn check_header(header: &[u8], what: &str) -> Result<usize> {
    ensure(&header[..8] == b"EFI PART", || {
        format!("{what} GPT header missing")
    })?;
    let size = u32_at(header, 12) as usize;
    ensure((92..=512).contains(&size), || {
        format!("{what} GPT header size {size} invalid")
    })?;
    let mut copy = header[..size].to_vec();
    copy[16..20].fill(0);
    ensure(crc32fast::hash(&copy) == u32_at(header, 16), || {
        format!("{what} GPT header CRC mismatch")
    })?;
    Ok(size)
}

fn sector(lba: u64) -> Result<u64> {
    lba.checked_mul(512)
        .ok_or_else(|| Error::invalid("GPT LBA overflow"))
}

/// Verify the protective MBR, primary/backup headers and tables, bounds and
/// overlaps; return the used partition entries in table order.
pub fn read(path: &Path) -> Result<Vec<Partition>> {
    read_table(path, false)
}

/// TillyOS installer and guided target layouts use fixed partition numbers.
/// Only for these layouts may callers use a vector index as the GPT slot.
pub fn read_contiguous(path: &Path) -> Result<Vec<Partition>> {
    read_table(path, true)
}

fn read_table(path: &Path, require_contiguous: bool) -> Result<Vec<Partition>> {
    ensure(std::fs::metadata(path).at(path)?.is_file(), || {
        format!("expected a regular GPT image: {}", path.display())
    })?;
    let mut file = File::open(path).at(path)?;
    let disk_size = file.metadata().at(path)?.len();
    let mbr = read_at(&mut file, path, 0, 512)?;
    ensure(mbr[510..512] == [0x55, 0xaa] && mbr[450] == 0xee, || {
        "protective MBR missing".into()
    })?;
    let header = read_at(&mut file, path, 512, 512)?;
    check_header(&header, "primary")?;
    let table_lba = u64_at(&header, 72);
    let count = u32_at(&header, 80) as usize;
    let width = u32_at(&header, 84) as usize;
    ensure((1..=128).contains(&count) && width == 128, || {
        "unexpected GPT table geometry".into()
    })?;
    let table = read_at(&mut file, path, sector(table_lba)?, count * width)?;
    let table_crc = crc32fast::hash(&table);
    ensure(table_crc == u32_at(&header, 88), || {
        "GPT table CRC mismatch".into()
    })?;
    let usable_end = disk_size.saturating_sub(33 * 512);
    let first_usable = u64_at(&header, 40);
    let last_usable = u64_at(&header, 48);
    let table_end = table_lba + table.len().div_ceil(512) as u64;
    ensure(
        table_lba >= 2 && table_end <= first_usable && first_usable <= last_usable,
        || "invalid GPT usable range".into(),
    )?;
    let mut parts = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for (index, entry) in table.chunks_exact(width).enumerate() {
        if entry[..16] == [0; 16] {
            continue;
        }
        ensure(!require_contiguous || index == parts.len(), || {
            format!(
                "missing GPT partition {} before partition {}",
                parts.len() + 1,
                index + 1
            )
        })?;
        let (first, last) = (u64_at(entry, 32), u64_at(entry, 40));
        ensure(
            first_usable <= first
                && first <= last
                && last <= last_usable
                && sector(last)? < usable_end,
            || "partition outside usable disk".into(),
        )?;
        let mut type_guid = [0; 16];
        type_guid.copy_from_slice(&entry[..16]);
        let mut unique_guid = [0; 16];
        unique_guid.copy_from_slice(&entry[16..32]);
        // The boot command line selects the root partition by PARTUUID.
        ensure(unique_guid != [0; 16] && ids.insert(unique_guid), || {
            format!(
                "missing or duplicate GPT PARTUUID {}",
                guid_string(&unique_guid)
            )
        })?;
        parts.push(Partition {
            first,
            last,
            attributes: u64_at(entry, 48),
            type_guid,
            unique_guid,
        });
    }
    let mut sorted: Vec<_> = parts.iter().map(|p| (p.first, p.last)).collect();
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        ensure(pair[0].1 < pair[1].0, || "overlapping partitions".into())?;
    }
    // The backup copy is checked independently of cgpt's own display.
    let backup_lba = (disk_size / 512).saturating_sub(1);
    ensure(
        backup_lba > 1 && u64_at(&header, 24) == 1 && u64_at(&header, 32) == backup_lba,
        || "invalid primary GPT header location".into(),
    )?;
    let backup = read_at(&mut file, path, sector(backup_lba)?, 512)?;
    check_header(&backup, "backup")?;
    ensure(
        u64_at(&backup, 24) == backup_lba && u64_at(&backup, 32) == 1,
        || "invalid backup GPT header location".into(),
    )?;
    // Usable LBAs, disk GUID, entry count and entry size describe the same
    // disk in both headers. Table and header locations differ by design.
    ensure(
        backup[40..72] == header[40..72] && backup[80..88] == header[80..88],
        || "backup GPT header disagrees with the primary header".into(),
    )?;
    let backup_table_lba = u64_at(&backup, 72);
    let backup_table_end = backup_table_lba.checked_add(table.len().div_ceil(512) as u64);
    ensure(
        backup_table_lba > last_usable && backup_table_end.is_some_and(|end| end <= backup_lba),
        || "invalid backup GPT table location".into(),
    )?;
    let backup_table = read_at(&mut file, path, sector(backup_table_lba)?, table.len())?;
    ensure(backup_table == table, || "backup GPT table differs".into())?;
    ensure(table_crc == u32_at(&backup, 88), || {
        "backup GPT table CRC mismatch".into()
    })?;
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::{TempDir, write};

    fn put32(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn put64(b: &mut [u8], at: usize, v: u64) {
        b[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }

    /// 2048-sector disk with two kernel partitions (64-127, second_start-255).
    fn fixture(second_start: u64) -> Vec<u8> {
        fixture_with_id(second_start, 2)
    }

    fn fixture_with_id(second_start: u64, second_id: u8) -> Vec<u8> {
        fixture_with_slot(second_start, second_id, 1)
    }

    fn fixture_with_slot(second_start: u64, second_id: u8, slot: usize) -> Vec<u8> {
        let mut table = vec![0u8; 128 * 128];
        for (index, first, last) in [(0usize, 64u64, 127u64), (slot, second_start, 255)] {
            let e = index * 128;
            table[e..e + 16].copy_from_slice(&CHROMEOS_KERNEL);
            table[e + 16] = if index == 0 { 1 } else { second_id };
            put64(&mut table, e + 32, first);
            put64(&mut table, e + 40, last);
            put64(&mut table, e + 48, 0x111 << 48);
        }
        let header = |current: u64, other: u64, entries: u64| {
            let mut h = vec![0u8; 512];
            h[..8].copy_from_slice(b"EFI PART");
            put32(&mut h, 8, 0x10000);
            put32(&mut h, 12, 92);
            put64(&mut h, 24, current);
            put64(&mut h, 32, other);
            put64(&mut h, 40, 34);
            put64(&mut h, 48, 2014);
            put64(&mut h, 72, entries);
            put32(&mut h, 80, 128);
            put32(&mut h, 84, 128);
            put32(&mut h, 88, crc32fast::hash(&table));
            let crc = crc32fast::hash(&h[..92]);
            put32(&mut h, 16, crc);
            h
        };
        let mut image = vec![0u8; 2048 * 512];
        image[450] = 0xee;
        image[510] = 0x55;
        image[511] = 0xaa;
        image[512..1024].copy_from_slice(&header(1, 2047, 2));
        image[1024..1024 + table.len()].copy_from_slice(&table);
        image[2015 * 512..2047 * 512].copy_from_slice(&table);
        image[2047 * 512..].copy_from_slice(&header(2047, 1, 2015));
        image
    }

    #[test]
    fn type_guids_match_their_textual_form() {
        assert_eq!(
            guid_string(&CHROMEOS_KERNEL),
            "fe3a2a5d-4f32-41a7-b725-accc3285a309"
        );
        assert_eq!(
            guid_string(&LINUX_SWAP),
            "0657fd6d-a4ab-43c4-84e5-0933c84b4f4f"
        );
    }

    #[test]
    fn fixed_layouts_do_not_renumber_partitions_across_unused_entries() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        write(&path, fixture_with_slot(128, 2, 2))?;
        assert_eq!(read(&path)?.len(), 2);
        assert!(
            read_contiguous(&path)
                .is_err_and(|err| err.to_string().contains("missing GPT partition 2"))
        );
        write(&path, fixture(128))?;
        assert_eq!(read_contiguous(&path)?, read(&path)?);
        Ok(())
    }

    #[test]
    fn valid_checksums_do_not_make_ambiguous_partition_ids_bootable() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        for id in [0, 1] {
            write(&path, fixture_with_id(128, id))?;
            assert!(read(&path).is_err_and(|err| err.to_string().contains("PARTUUID")));
        }
        Ok(())
    }

    #[test]
    fn valid_table_attributes_and_partuuid() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        write(&path, fixture(128))?;
        let parts = read(&path)?;
        assert_eq!(parts.len(), 2);
        assert!(parts[0].is_chromeos_kernel());
        assert_eq!(
            (parts[0].priority(), parts[0].tries(), parts[0].successful()),
            (1, 1, true)
        );
        assert_eq!(parts[0].partuuid(), "00000001-0000-0000-0000-000000000000");
        Ok(())
    }

    #[test]
    fn corrupt_headers_tables_and_overlap_are_rejected() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        // Primary header, primary table, backup table and backup header bytes.
        for offset in [520, 1024, 2015 * 512 + 10, 2047 * 512 + 10] {
            let mut damaged = fixture(128);
            damaged[offset] ^= 1;
            write(&path, damaged)?;
            assert!(read(&path).is_err(), "corruption at {offset} accepted");
        }
        write(&path, fixture(100))?;
        let error = read(&path).err().map(|e| e.to_string()).unwrap_or_default();
        assert!(error.contains("overlapping"), "{error}");
        Ok(())
    }

    #[test]
    fn backup_header_must_record_the_correct_table_crc() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        let mut image = fixture(128);
        let backup = &mut image[2047 * 512..];
        let wrong_crc = u32_at(backup, 88) ^ 1;
        put32(backup, 88, wrong_crc);
        put32(backup, 16, 0);
        let header_crc = crc32fast::hash(&backup[..92]);
        put32(backup, 16, header_crc);
        write(&path, image)?;
        let error = read(&path)
            .err()
            .ok_or_else(|| Error::invalid("wrong backup table checksum accepted"))?;
        assert!(error.to_string().contains("backup GPT table CRC mismatch"));
        Ok(())
    }

    #[test]
    fn rejects_backup_header_that_describes_a_different_disk() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        for field in [40, 48, 56, 80, 84] {
            let mut image = fixture(128);
            let backup = &mut image[2047 * 512..];
            backup[field] ^= 1;
            put32(backup, 16, 0);
            let header_crc = crc32fast::hash(&backup[..92]);
            put32(backup, 16, header_crc);
            write(&path, image)?;
            let error = read(&path).err().map(|e| e.to_string()).unwrap_or_default();
            assert!(error.contains("backup GPT header disagrees"), "{error}");
        }
        Ok(())
    }

    #[test]
    fn partitions_must_fit_the_declared_usable_range() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        for (field, limit) in [(40, 65), (48, 254)] {
            let mut image = fixture(128);
            for lba in [1, 2047] {
                let header = &mut image[lba * 512..][..512];
                put64(header, field, limit);
                put32(header, 16, 0);
                let crc = crc32fast::hash(&header[..92]);
                put32(header, 16, crc);
            }
            write(&path, image)?;
            let error = read(&path)
                .err()
                .ok_or_else(|| Error::invalid("out-of-range partition was accepted"))?;
            assert!(error.to_string().contains("partition outside usable disk"));
        }
        Ok(())
    }

    #[test]
    fn gpt_rejects_nonregular_inputs_before_opening_them() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let fifo = dir.path().join("fifo");
        crate::process::Cmd::new("mkfifo").arg(&fifo).run()?;
        for path in [dir.path(), fifo.as_path()] {
            let error = read(path)
                .err()
                .ok_or_else(|| Error::invalid("non-regular GPT image accepted"))?;
            assert!(error.to_string().contains("expected a regular GPT image"));
        }
        Ok(())
    }

    #[test]
    fn backup_gpt_must_use_its_own_header_and_table() -> Result<()> {
        let dir = TempDir::new("tillyos-gpt-")?;
        let path = dir.path().join("disk.img");
        for (lba, field, value) in [(1, 32, 1), (2047, 72, 2)] {
            let mut image = fixture(128);
            let header = &mut image[lba * 512..][..512];
            put64(header, field, value);
            put32(header, 16, 0);
            let crc = crc32fast::hash(&header[..92]);
            put32(header, 16, crc);
            write(&path, image)?;
            assert!(read(&path).is_err(), "primary GPT accepted as backup");
        }
        Ok(())
    }
}
