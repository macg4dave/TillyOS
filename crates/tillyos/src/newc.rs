//! Reader and writer for concatenated cpio "newc" archives (Linux initramfs).

use std::collections::BTreeMap;
use std::io::{self, Write};

use crate::error::{Error, Result, ensure};

const MAGIC: &[u8; 6] = b"070701";
const HEADER_LEN: usize = 110;
const TRAILER: &str = "TRAILER!!!";
// Header field indices (after the magic), see cpio(5) "New ASCII Format".
const MODE: usize = 1;
const FILESIZE: usize = 6;
const NAMESIZE: usize = 11;

/// One archive member with every header field preserved (inode, owner, link
/// count, device numbers, mtime), so filtered archives keep device nodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// Name without its NUL terminator and any NUL padding (may start with `./`).
    pub name: String,
    pub fields: [u32; 13],
    pub data: Vec<u8>,
}

impl Record {
    /// Name without a leading `./`.
    pub fn path(&self) -> &str {
        self.name.strip_prefix("./").unwrap_or(&self.name)
    }
    pub fn mode(&self) -> u32 {
        self.fields[MODE]
    }
}

/// Content view used by validation: last entry for each path wins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub mode: u32,
    pub data: Vec<u8>,
}

impl Entry {
    pub fn is_regular_file(&self) -> bool {
        self.mode & 0o170000 == 0o100000
    }

    pub fn is_symlink(&self) -> bool {
        self.mode & 0o170000 == 0o120000
    }
}

/// Every member of every concatenated archive, in order, without trailers.
pub fn read(data: &[u8]) -> Result<Vec<Record>> {
    let mut records = Vec::new();
    let mut at = 0;
    while at < data.len() {
        if data[at] == 0 {
            at += 1;
            continue;
        }
        let header = data
            .get(at..at + HEADER_LEN)
            .ok_or_else(|| Error::invalid(format!("truncated newc header at {at}")))?;
        ensure(&header[..6] == MAGIC || &header[..6] == b"070702", || {
            format!("invalid newc header at {at}")
        })?;
        let mut fields = [0u32; 13];
        for (i, field) in fields.iter_mut().enumerate() {
            let text = std::str::from_utf8(&header[6 + i * 8..14 + i * 8])
                .map_err(|_| Error::invalid("newc field is not ASCII"))?;
            *field = u32::from_str_radix(text, 16)
                .map_err(|_| Error::invalid("newc field is not hex"))?;
        }
        let (size, name_size) = (fields[FILESIZE] as usize, fields[NAMESIZE] as usize);
        let name_start = at + HEADER_LEN;
        let name_end = name_start
            .checked_add(name_size)
            .ok_or_else(|| Error::invalid("newc name size overflow"))?;
        let name_bytes = data
            .get(name_start..name_end)
            .ok_or_else(|| Error::invalid("truncated newc name"))?;
        let nul = name_bytes
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| Error::invalid("newc name without NUL terminator"))?;
        ensure(
            nul > 0 && name_bytes[nul..].iter().all(|&byte| byte == 0),
            || "newc entry has an empty name or invalid name padding".into(),
        )?;
        let name = std::str::from_utf8(&name_bytes[..nul])
            .map_err(|_| Error::invalid("newc name is not UTF-8"))?;
        let start = (name_end + 3) & !3;
        let end = start
            .checked_add(size)
            .filter(|&end| end <= data.len())
            .ok_or_else(|| Error::invalid("truncated newc entry"))?;
        if name != TRAILER {
            records.push(Record {
                name: name.to_owned(),
                fields,
                data: data[start..end].to_vec(),
            });
        }
        at = (end + 3) & !3;
    }
    Ok(records)
}

/// The effective contents: later entries replace earlier ones with the same
/// path, as the kernel does when unpacking an appended overlay.
pub fn parse(data: &[u8]) -> Result<BTreeMap<String, Entry>> {
    Ok(read(data)?
        .into_iter()
        .map(|r| {
            let path = r.path().to_owned();
            (
                path,
                Entry {
                    mode: r.mode(),
                    data: r.data,
                },
            )
        })
        .collect())
}

/// Serialise `records` as one newc archive with a trailer, padded to 512 bytes.
pub fn write(records: &[Record]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    write_to(records, &mut out).map_err(|err| Error::invalid(err.to_string()))?;
    Ok(out)
}

pub(crate) fn write_to(records: &[Record], mut out: impl Write) -> io::Result<()> {
    let mut offset = 0;
    let invalid = |msg| io::Error::new(io::ErrorKind::InvalidInput, msg);
    let trailer = Record {
        name: TRAILER.to_owned(),
        fields: [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        data: Vec::new(),
    };
    for record in records.iter().chain(std::iter::once(&trailer)) {
        let mut fields = record.fields;
        fields[FILESIZE] = u32::try_from(record.data.len())
            .map_err(|_| invalid(format!("{} is too large for newc", record.name)))?;
        fields[NAMESIZE] = u32::try_from(record.name.len() + 1)
            .map_err(|_| invalid("newc name too long".to_owned()))?;
        out.write_all(MAGIC)?;
        for field in fields {
            write!(out, "{field:08x}")?;
        }
        out.write_all(record.name.as_bytes())?;
        let header = HEADER_LEN + record.name.len() + 1;
        let aligned = header.next_multiple_of(4);
        out.write_all(&[0; 4][..1 + aligned - header])?;
        out.write_all(&record.data)?;
        let size = record.data.len().next_multiple_of(4);
        out.write_all(&[0; 3][..size - record.data.len()])?;
        offset = (offset + aligned + size) % 512;
    }
    out.write_all(&[0; 512][..(512 - offset) % 512])?;
    out.flush()
}

#[cfg(test)]
pub(crate) fn entry(name: &str, content: &[u8], mode: u32) -> Vec<u8> {
    let record = Record {
        name: name.to_owned(),
        fields: [1, mode, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        data: content.to_vec(),
    };
    let mut out = b"070701".to_vec();
    let mut fields = record.fields;
    fields[FILESIZE] = content.len() as u32;
    fields[NAMESIZE] = name.len() as u32 + 1;
    for f in fields {
        out.extend_from_slice(format!("{f:08x}").as_bytes());
    }
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    out.resize((out.len() + 3) & !3, 0);
    out.extend_from_slice(content);
    out.resize((out.len() + 3) & !3, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_archive_wins_and_modes_are_kept() -> Result<()> {
        let mut data = entry("etc/policy", b"old", 0o100644);
        data.extend(entry("TRAILER!!!", b"", 0));
        data.extend([0; 16]);
        data.extend(entry("etc/policy", b"new", 0o100755));
        data.extend(entry("TRAILER!!!", b"", 0));
        let entries = parse(&data)?;
        let policy = entries
            .get("etc/policy")
            .ok_or_else(|| Error::invalid("missing"))?;
        assert_eq!(
            (policy.mode, policy.data.as_slice()),
            (0o100755, &b"new"[..])
        );
        Ok(())
    }

    #[test]
    fn broken_archives_are_rejected() {
        assert!(parse(b"bad").is_err());
        let full = entry("test", b"abcd", 0o100644);
        assert!(parse(&full[..full.len() - 2]).is_err());
    }

    #[test]
    fn names_support_nul_padding_and_require_a_terminator() -> Result<()> {
        // c_namesize includes optional NUL padding, separate from alignment.
        let mut padded = entry("etc/policy\0\0\0", b"first", 0o100644);
        padded.extend(entry("TRAILER!!!\0", b"", 0));
        padded.extend(entry("etc/policy", b"last", 0o100644));
        let records = read(&padded)?;
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].name, "etc/policy");
        assert_eq!(records[0].data, b"first");
        assert_eq!(parse(&padded)?["etc/policy"].data, b"last");

        let mut unterminated = entry("test", b"data", 0o100644);
        unterminated[HEADER_LEN + 4] = b'x';
        assert!(read(&unterminated).is_err());
        assert!(read(&entry("test\0x", b"data", 0o100644)).is_err());
        Ok(())
    }

    #[test]
    fn streamed_archive_matches_newc_layout_across_block_boundaries() -> Result<()> {
        let mut expected = Vec::new();
        for n in 0..4 {
            expected.extend(entry(&"x".repeat(n + 1), &vec![42; 512 + n], 0o100644));
        }
        let records = read(&expected)?;
        let mut trailer = entry(TRAILER, b"", 0);
        trailer[6..14].copy_from_slice(b"00000000"); // Trailer inode.
        expected.extend(trailer);
        expected.resize(expected.len().next_multiple_of(512), 0);
        assert_eq!(write(&records)?, expected);
        let mut short = [0; 512];
        assert!(write_to(&records, &mut short[..]).is_err());
        Ok(())
    }

    #[test]
    fn write_round_trips_every_header_field() -> Result<()> {
        let device = Record {
            name: "./dev/console".into(),
            // Character device 5:1, with inode, owner and mtime set.
            fields: [7, 0o020600, 0, 5, 1, 1_700_000_000, 0, 0, 0, 5, 1, 0, 0],
            data: vec![],
        };
        let file = Record {
            name: "etc/hostname".into(),
            fields: [8, 0o100644, 0, 0, 1, 42, 0, 3, 1, 0, 0, 0, 0],
            data: b"tillyos\n".to_vec(),
        };
        let archive = write(&[device.clone(), file.clone()])?;
        assert_eq!(archive.len() % 512, 0);
        let back = read(&archive)?;
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].fields[..6], device.fields[..6]);
        assert_eq!(back[0].fields[9..11], [5, 1], "rdev lost");
        assert_eq!(back[1].data, file.data);
        assert_eq!(back[1].path(), "etc/hostname");
        assert_eq!(back[0].path(), "dev/console");
        Ok(())
    }
}
