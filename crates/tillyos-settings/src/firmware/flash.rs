//! The AP firmware flash through `flashrom`'s `linux_mtd` programmer. Root only.
//! Only regions outside write protection (RW_NVRAM) are ever written.
//!
//! Debian's flashrom has no ChromiumOS `host` programmer, so `crossystem`
//! cannot reach the flash on ARM; this module reads and writes whole named
//! regions instead.

use std::fs;
use std::path::Path;

use tillyos::error::{Error, IoContext, Result};
use tillyos::fsutil::TempDir;
use tillyos::process::Cmd;

const FLASHROM: &str = "/usr/sbin/flashrom";

/// A whole-flash image in which only the regions read hold flash contents.
pub(crate) struct Image {
    pub(crate) bytes: Vec<u8>,
}

/// The `linux_mtd` programmer for the NOR flash (the AP firmware).
pub(crate) fn programmer() -> Result<String> {
    let class = Path::new("/sys/class/mtd");
    let mut found = Vec::new();
    for entry in fs::read_dir(class).at(class)? {
        let path = entry.at(class)?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(number) = name
            .strip_prefix("mtd")
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
        if kind.trim() == "nor" {
            found.push(number.to_owned());
        }
    }
    match found.as_slice() {
        [number] => Ok(format!("linux_mtd:dev={number}")),
        [] => Err(Error::invalid("no firmware flash (MTD NOR device) found")),
        _ => Err(Error::invalid(
            "more than one MTD NOR device; cannot tell which is the firmware",
        )),
    }
}

/// Read `regions` (named in the flash's FMAP).
pub(crate) fn read(regions: &[&str]) -> Result<Image> {
    let dir = TempDir::new("tillyos-firmware")?;
    let file = dir.path().join("image.bin");
    let mut cmd = Cmd::new(FLASHROM).args(["-p", &programmer()?, "--fmap"]);
    for region in regions {
        cmd = cmd.args(["-i", region]);
    }
    cmd.arg("-r").arg(&file).run()?;
    Ok(Image {
        bytes: fs::read(&file).at(&file)?,
    })
}

/// Write `region` from a whole-flash image, verifying only that region.
pub(crate) fn write(image: &[u8], region: &str) -> Result<()> {
    let dir = TempDir::new("tillyos-firmware")?;
    let file = dir.path().join("image.bin");
    fs::write(&file, image).at(&file)?;
    Cmd::new(FLASHROM)
        .args(["-p", &programmer()?, "--fmap", "-i", region, "-N", "-w"])
        .arg(&file)
        .run()
}
