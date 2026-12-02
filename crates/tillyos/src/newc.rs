//! Reader for concatenated cpio "newc" archives (Linux initramfs format).

use std::collections::BTreeMap;

use crate::error::{Error, Result, ensure};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub mode: u32,
    pub data: Vec<u8>,
}

impl Entry {
    pub fn is_symlink(&self) -> bool {
        self.mode & 0o170000 == 0o120000
    }
}

/// Parse every archive in `data`; later entries replace earlier ones with the
/// same name, as the kernel does when unpacking an appended overlay.
pub fn parse(data: &[u8]) -> Result<BTreeMap<String, Entry>> {
    let mut entries = BTreeMap::new();
    let mut at = 0;
    while at < data.len() {
        if data[at] == 0 {
            at += 1;
            continue;
        }
        let header = data
            .get(at..at + 110)
            .ok_or_else(|| Error::invalid(format!("truncated newc header at {at}")))?;
        ensure(
            &header[..6] == b"070701" || &header[..6] == b"070702",
            || format!("invalid newc header at {at}"),
        )?;
        let field = |i: usize| -> Result<usize> {
            let text = std::str::from_utf8(&header[6 + i * 8..14 + i * 8])
                .map_err(|_| Error::invalid("newc field is not ASCII"))?;
            usize::from_str_radix(text, 16).map_err(|_| Error::invalid("newc field is not hex"))
        };
        let mode = u32::try_from(field(1)?).map_err(|_| Error::invalid("newc mode too large"))?;
        let (size, name_size) = (field(6)?, field(11)?);
        ensure(name_size >= 1, || "newc entry without name".into())?;
        let name_start = at + 110;
        let name_bytes = data
            .get(name_start..name_start + name_size - 1)
            .ok_or_else(|| Error::invalid("truncated newc name"))?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| Error::invalid("newc name is not UTF-8"))?;
        let start = (name_start + name_size + 3) & !3;
        let end = start
            .checked_add(size)
            .filter(|&end| end <= data.len())
            .ok_or_else(|| Error::invalid("truncated newc entry"))?;
        if name != "TRAILER!!!" {
            let name = name.strip_prefix("./").unwrap_or(name).to_owned();
            entries.insert(
                name,
                Entry {
                    mode,
                    data: data[start..end].to_vec(),
                },
            );
        }
        at = (end + 3) & !3;
    }
    Ok(entries)
}

#[cfg(test)]
pub(crate) fn entry(name: &str, content: &[u8], mode: u32) -> Vec<u8> {
    let fields = [
        1,
        mode,
        0,
        0,
        1,
        0,
        content.len() as u32,
        0,
        0,
        0,
        0,
        name.len() as u32 + 1,
        0,
    ];
    let mut out = b"070701".to_vec();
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
}
