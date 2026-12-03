//! The flash map (FMAP): the table of named regions coreboot keeps in the
//! AP flash. TillyOS reads it to find the RW_NVRAM region.

use tillyos::error::{Error, Result};

const SIGNATURE: &[u8; 8] = b"__FMAP__";
/// Signature, version (2 bytes), base (8), size (4), name (32), area count (2).
const HEADER_LEN: usize = 56;
/// Offset (4), size (4), name (32), flags (2).
const AREA_LEN: usize = 42;
const NAME_LEN: usize = 32;

/// One named region of the flash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) name: String,
    pub(crate) offset: usize,
    pub(crate) size: usize,
}

impl Area {
    /// The region's bytes in a whole-flash image.
    pub(crate) fn bytes<'a>(&self, image: &'a [u8]) -> Result<&'a [u8]> {
        image
            .get(self.offset..)
            .and_then(|tail| tail.get(..self.size))
            .ok_or_else(|| {
                Error::invalid(format!("flash region {} is outside the image", self.name))
            })
    }

    pub(crate) fn bytes_mut<'a>(&self, image: &'a mut [u8]) -> Result<&'a mut [u8]> {
        image
            .get_mut(self.offset..)
            .and_then(|tail| tail.get_mut(..self.size))
            .ok_or_else(|| {
                Error::invalid(format!("flash region {} is outside the image", self.name))
            })
    }
}

/// Find the FMAP in a whole-flash image and return its areas.
pub(crate) fn parse(image: &[u8]) -> Result<Vec<Area>> {
    let start = image
        .windows(SIGNATURE.len())
        .position(|window| window == SIGNATURE)
        .ok_or_else(|| Error::invalid("the firmware has no flash map (FMAP)"))?;
    let header = image
        .get(start..start + HEADER_LEN)
        .ok_or_else(|| Error::invalid("the flash map is cut short"))?;
    let count = usize::from(u16::from_le_bytes([header[54], header[55]]));
    (0..count)
        .map(|index| {
            let at = start + HEADER_LEN + index * AREA_LEN;
            let area = image
                .get(at..at + AREA_LEN)
                .ok_or_else(|| Error::invalid("the flash map is cut short"))?;
            let name = &area[8..8 + NAME_LEN];
            let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(NAME_LEN)];
            Ok(Area {
                name: String::from_utf8_lossy(name).into_owned(),
                offset: u32_at(area, 0) as usize,
                size: u32_at(area, 4) as usize,
            })
        })
        .collect()
}

/// The area called `name`.
pub(crate) fn find<'a>(areas: &'a [Area], name: &str) -> Result<&'a Area> {
    let mut matches = areas.iter().filter(|area| area.name == name);
    let area = matches
        .next()
        .ok_or_else(|| Error::invalid(format!("the flash map has no {name} region")))?;
    if matches.next().is_some() {
        return Err(Error::invalid(format!(
            "the flash map has multiple {name} regions"
        )));
    }
    Ok(area)
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A whole-flash image of `size` bytes with an FMAP at `at` listing `areas`.
    pub(crate) fn image_with_fmap(size: usize, at: usize, areas: &[(&str, u32, u32)]) -> Vec<u8> {
        let mut image = vec![0xff; size];
        let mut fmap = Vec::new();
        fmap.extend_from_slice(SIGNATURE);
        fmap.extend_from_slice(&[1, 1]);
        fmap.extend_from_slice(&0u64.to_le_bytes());
        fmap.extend_from_slice(&(size as u32).to_le_bytes());
        fmap.extend_from_slice(&[0; NAME_LEN]);
        fmap.extend_from_slice(&(areas.len() as u16).to_le_bytes());
        for (name, offset, len) in areas {
            fmap.extend_from_slice(&offset.to_le_bytes());
            fmap.extend_from_slice(&len.to_le_bytes());
            let mut field = [0u8; NAME_LEN];
            field[..name.len()].copy_from_slice(name.as_bytes());
            fmap.extend_from_slice(&field);
            fmap.extend_from_slice(&0u16.to_le_bytes());
        }
        image[at..at + fmap.len()].copy_from_slice(&fmap);
        image
    }

    #[test]
    fn finds_areas() -> Result<()> {
        let image = image_with_fmap(4096, 100, &[("GBB", 1024, 256), ("RW_NVRAM", 2048, 512)]);
        let areas = parse(&image)?;
        assert_eq!(
            find(&areas, "RW_NVRAM")?,
            &Area {
                name: "RW_NVRAM".into(),
                offset: 2048,
                size: 512
            }
        );
        assert_eq!(find(&areas, "GBB")?.bytes(&image)?.len(), 256);
        assert!(find(&areas, "RW_LEGACY").is_err());
        Ok(())
    }

    #[test]
    fn refuses_missing_or_short_maps() {
        assert!(parse(&[0xff; 64]).is_err());
        let mut image = vec![0xff; 64];
        image[..8].copy_from_slice(SIGNATURE);
        assert!(parse(&image).is_err());
    }

    #[test]
    fn refuses_ambiguous_regions() -> Result<()> {
        let image = image_with_fmap(4096, 0, &[("RW_NVRAM", 1024, 512), ("RW_NVRAM", 2048, 512)]);
        assert!(find(&parse(&image)?, "RW_NVRAM").is_err());
        Ok(())
    }
}
