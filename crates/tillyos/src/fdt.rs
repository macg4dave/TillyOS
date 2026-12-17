//! Minimal flattened device tree (DTB/FIT) reader and writer.
//!
//! Enough to read FIT images and embedded DTBs and to replace one property;
//! `mkimage -F` recomputes FIT hashes afterwards. Format reference:
//! Devicetree Specification v0.4, chapter 5.

use std::collections::HashMap;

use crate::error::{Error, Result, ensure};

const MAGIC: u32 = 0xd00d_feed;
const BEGIN_NODE: u32 = 1;
const END_NODE: u32 = 2;
const PROP: u32 = 3;
const NOP: u32 = 4;
const END: u32 = 9;
const HEADER_LEN: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    pub props: Vec<(String, Vec<u8>)>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn prop(&self, name: &str) -> Option<&[u8]> {
        self.props
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_slice())
    }

    /// A string property without its terminating NUL.
    pub fn prop_str(&self, name: &str) -> Option<&str> {
        let value = self.prop(name)?;
        std::str::from_utf8(value.strip_suffix(&[0])?).ok()
    }

    /// A NUL-separated string-list property.
    pub fn prop_strings(&self, name: &str) -> Vec<&str> {
        self.prop(name)
            .map(|v| {
                v.split(|&b| b == 0)
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| std::str::from_utf8(s).ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_prop(&mut self, name: &str, value: Vec<u8>) {
        match self.props.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = value,
            None => self.props.push((name.to_owned(), value)),
        }
    }

    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn child_mut(&mut self, name: &str) -> Option<&mut Node> {
        self.children.iter_mut().find(|c| c.name == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fdt {
    pub boot_cpuid: u32,
    pub reservations: Vec<(u64, u64)>,
    pub root: Node,
}

impl Fdt {
    /// Node at an absolute path such as `/images/ramdisk-1`.
    pub fn node(&self, path: &str) -> Option<&Node> {
        path.split('/')
            .filter(|p| !p.is_empty())
            .try_fold(&self.root, |node, part| node.child(part))
    }

    pub fn node_mut(&mut self, path: &str) -> Option<&mut Node> {
        path.split('/')
            .filter(|p| !p.is_empty())
            .try_fold(&mut self.root, |node, part| node.child_mut(part))
    }

    pub fn require(&self, path: &str) -> Result<&Node> {
        self.node(path)
            .ok_or_else(|| Error::invalid(format!("device tree node {path} missing")))
    }

    pub fn require_prop(&self, path: &str, name: &str) -> Result<&[u8]> {
        self.require(path)?
            .prop(name)
            .ok_or_else(|| Error::invalid(format!("property {path}:{name} missing")))
    }

    pub fn parse(data: &[u8]) -> Result<Fdt> {
        let reader = Reader { data };
        ensure(data.len() >= HEADER_LEN, || "device tree too short".into())?;
        ensure(reader.u32(0)? == MAGIC, || {
            "not a device tree (bad magic)".into()
        })?;
        let total = reader.u32(4)? as usize;
        ensure(total <= data.len(), || "device tree truncated".into())?;
        ensure(total >= HEADER_LEN, || {
            "device tree total size is smaller than the header".into()
        })?;
        let reader = Reader {
            data: &data[..total],
        };
        let off_struct = reader.u32(8)? as usize;
        let off_strings = reader.u32(12)? as usize;
        let off_rsv = reader.u32(16)? as usize;
        let version = reader.u32(20)?;
        ensure(version >= 16, || {
            format!("unsupported device tree version {version}")
        })?;
        let boot_cpuid = reader.u32(28)?;
        let size_strings = reader.u32(32)? as usize;
        let strings = reader.slice(off_strings, size_strings)?;

        let mut reservations = Vec::new();
        let mut at = off_rsv;
        loop {
            let (address, size) = (reader.u64(at)?, reader.u64(at + 8)?);
            at += 16;
            if address == 0 && size == 0 {
                break;
            }
            reservations.push((address, size));
        }

        // Version 16 has no size_dt_struct. Its structure ends before
        // the strings block. Later headers give an explicit byte count.
        let available = off_strings
            .checked_sub(off_struct)
            .ok_or_else(|| Error::invalid("device tree structure follows strings"))?;
        let size = if version >= 17 {
            reader.u32(36)? as usize
        } else {
            available
        };
        ensure(size <= available, || {
            "device tree structure overlaps strings".into()
        })?;
        let reader = Reader {
            data: reader.slice(off_struct, size)?,
        };
        let mut at = 0;
        let mut stack: Vec<Node> = Vec::new();
        let mut root = None;
        loop {
            let token = reader.u32(at)?;
            at += 4;
            match token {
                BEGIN_NODE => {
                    let name = reader.cstr(at)?;
                    at = align4(at + name.len() + 1);
                    stack.push(Node {
                        name: name.to_owned(),
                        ..Node::default()
                    });
                }
                END_NODE => {
                    let node = stack
                        .pop()
                        .ok_or_else(|| Error::invalid("unbalanced device tree node"))?;
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(node),
                        None => {
                            ensure(root.is_none(), || "multiple device tree roots".into())?;
                            root = Some(node);
                        }
                    }
                }
                PROP => {
                    let len = reader.u32(at)? as usize;
                    let name_off = reader.u32(at + 4)? as usize;
                    let value = reader.slice(at + 8, len)?.to_vec();
                    at = align4(at + 8 + len);
                    let name = Reader { data: strings }.cstr(name_off)?.to_owned();
                    stack
                        .last_mut()
                        .ok_or_else(|| Error::invalid("property outside any node"))?
                        .props
                        .push((name, value));
                }
                NOP => {}
                END => break,
                other => return Err(Error::invalid(format!("bad device tree token {other}"))),
            }
        }
        ensure(stack.is_empty(), || "unterminated device tree node".into())?;
        let root = root.ok_or_else(|| Error::invalid("device tree has no root"))?;
        Ok(Fdt {
            boot_cpuid,
            reservations,
            root,
        })
    }

    /// Serialise as a version-17 blob.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut strings = Vec::new();
        let mut offsets: HashMap<&str, u32> = HashMap::new();
        let mut structure = Vec::new();
        write_node(&self.root, &mut structure, &mut strings, &mut offsets)?;
        structure.extend_from_slice(&END.to_be_bytes());

        let mut rsv = Vec::new();
        for (address, size) in self.reservations.iter().chain([(0, 0)].iter()) {
            rsv.extend_from_slice(&address.to_be_bytes());
            rsv.extend_from_slice(&size.to_be_bytes());
        }
        let off_rsv = align8(HEADER_LEN);
        let off_struct = off_rsv + rsv.len();
        let off_strings = off_struct + structure.len();
        let total = off_strings + strings.len();
        let field =
            |v: usize| u32::try_from(v).map_err(|_| Error::invalid("device tree exceeds 4 GiB"));
        let mut out = Vec::with_capacity(total);
        for value in [
            MAGIC,
            field(total)?,
            field(off_struct)?,
            field(off_strings)?,
            field(off_rsv)?,
            17,
            16,
            self.boot_cpuid,
            field(strings.len())?,
            field(structure.len())?,
        ] {
            out.extend_from_slice(&value.to_be_bytes());
        }
        out.resize(off_rsv, 0);
        out.extend_from_slice(&rsv);
        out.extend_from_slice(&structure);
        out.extend_from_slice(&strings);
        Ok(out)
    }
}

fn write_node<'a>(
    node: &'a Node,
    out: &mut Vec<u8>,
    strings: &mut Vec<u8>,
    offsets: &mut HashMap<&'a str, u32>,
) -> Result<()> {
    out.extend_from_slice(&BEGIN_NODE.to_be_bytes());
    out.extend_from_slice(node.name.as_bytes());
    out.push(0);
    out.resize(align4(out.len()), 0);
    for (name, value) in &node.props {
        let offset = match offsets.get(name.as_str()) {
            Some(&o) => o,
            None => {
                let o = u32::try_from(strings.len())
                    .map_err(|_| Error::invalid("device tree strings too large"))?;
                strings.extend_from_slice(name.as_bytes());
                strings.push(0);
                offsets.insert(name.as_str(), o);
                o
            }
        };
        let len = u32::try_from(value.len())
            .map_err(|_| Error::invalid("device tree property too large"))?;
        out.extend_from_slice(&PROP.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(value);
        out.resize(align4(out.len()), 0);
    }
    for child in &node.children {
        write_node(child, out, strings, offsets)?;
    }
    out.extend_from_slice(&END_NODE.to_be_bytes());
    Ok(())
}

fn align4(v: usize) -> usize {
    (v + 3) & !3
}

fn align8(v: usize) -> usize {
    (v + 7) & !7
}

struct Reader<'a> {
    data: &'a [u8],
}

impl Reader<'_> {
    fn slice(&self, at: usize, len: usize) -> Result<&[u8]> {
        at.checked_add(len)
            .and_then(|end| self.data.get(at..end))
            .ok_or_else(|| Error::invalid("device tree field out of bounds"))
    }
    fn u32(&self, at: usize) -> Result<u32> {
        let mut v = [0; 4];
        v.copy_from_slice(self.slice(at, 4)?);
        Ok(u32::from_be_bytes(v))
    }
    fn u64(&self, at: usize) -> Result<u64> {
        let mut v = [0; 8];
        v.copy_from_slice(self.slice(at, 8)?);
        Ok(u64::from_be_bytes(v))
    }
    fn cstr(&self, at: usize) -> Result<&str> {
        let rest = self
            .data
            .get(at..)
            .ok_or_else(|| Error::invalid("device tree string out of bounds"))?;
        let end = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| Error::invalid("unterminated device tree string"))?;
        std::str::from_utf8(&rest[..end])
            .map_err(|_| Error::invalid("device tree string is not UTF-8"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Fdt {
        let ramdisk = Node {
            name: "ramdisk-1".into(),
            props: vec![
                ("description".into(), b"initrd\0".to_vec()),
                ("data".into(), vec![1, 2, 3]),
            ],
            children: vec![Node {
                name: "hash-1".into(),
                props: vec![("algo".into(), b"crc32\0".to_vec())],
                children: vec![],
            }],
        };
        Fdt {
            boot_cpuid: 0,
            reservations: vec![(0x1000, 0x2000)],
            root: Node {
                name: String::new(),
                props: vec![("compatible".into(), b"google,a\0google,b\0".to_vec())],
                children: vec![Node {
                    name: "images".into(),
                    props: vec![],
                    children: vec![ramdisk],
                }],
            },
        }
    }

    #[test]
    fn round_trip_and_property_replacement() -> Result<()> {
        let mut tree = sample();
        let parsed = Fdt::parse(&tree.to_bytes()?)?;
        assert_eq!(parsed, tree);
        assert_eq!(
            parsed.root.prop_strings("compatible"),
            ["google,a", "google,b"]
        );
        assert_eq!(
            parsed.require("/images/ramdisk-1")?.prop_str("description"),
            Some("initrd")
        );
        let big = vec![7u8; 100_001];
        tree.node_mut("/images/ramdisk-1")
            .ok_or_else(|| Error::invalid("missing"))?
            .set_prop("data", big.clone());
        let replaced = Fdt::parse(&tree.to_bytes()?)?;
        assert_eq!(
            replaced.require_prop("/images/ramdisk-1", "data")?,
            big.as_slice()
        );
        assert_eq!(replaced.reservations, vec![(0x1000, 0x2000)]);
        Ok(())
    }

    #[test]
    fn structure_must_contain_its_end_token_without_borrowing_padding() -> Result<()> {
        let mut blob = sample().to_bytes()?;
        let size = Reader { data: &blob }.u32(36)?;
        // Keep the END token in the file, outside the declared structure.
        blob[36..40].copy_from_slice(&(size - 4).to_be_bytes());
        assert!(Fdt::parse(&blob).is_err());
        blob[36..40].copy_from_slice(&(size + 4).to_be_bytes());
        assert!(Fdt::parse(&blob).is_err());
        blob[20..24].copy_from_slice(&16u32.to_be_bytes());
        assert_eq!(Fdt::parse(&blob)?, sample());
        Ok(())
    }

    #[test]
    fn malformed_blobs_are_rejected() -> Result<()> {
        let good = sample().to_bytes()?;
        assert!(Fdt::parse(&good[..20]).is_err());
        let mut bad_magic = good.clone();
        bad_magic[0] ^= 1;
        assert!(Fdt::parse(&bad_magic).is_err());
        let mut truncated = good.clone();
        truncated.truncate(good.len() - 8);
        assert!(Fdt::parse(&truncated).is_err());
        let mut short_header_size = good.clone();
        short_header_size[4..8].copy_from_slice(&(HEADER_LEN as u32).to_be_bytes());
        assert!(Fdt::parse(&short_header_size).is_err());

        let mut padded = good.clone();
        padded.extend_from_slice(b"outside the DTB");
        assert_eq!(Fdt::parse(&padded)?, sample());
        Ok(())
    }
}
