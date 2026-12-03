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

/// Keep flash access serialized across settings processes for the full transaction.
pub(crate) struct Flash {
    programmer: String,
    _lock: fs::File,
}

/// The `linux_mtd` programmer for the NOR flash (the AP firmware).
pub(crate) fn programmer() -> Result<String> {
    if !Path::new("/proc/device-tree/firmware/chromeos").is_dir() {
        return Err(Error::invalid("Chromebook firmware was not detected"));
    }
    let class = Path::new("/sys/class/mtd");
    let mut found = Vec::new();
    for entry in fs::read_dir(class).at(class)? {
        let path = entry.at(class)?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(number) = name
            .strip_prefix("mtd")
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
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

#[cfg(target_os = "linux")]
fn lock() -> Result<fs::File> {
    lock_at(Path::new("/run/tillyos-firmware.lock"))
}

#[cfg(target_os = "linux")]
fn lock_at(path: &Path) -> Result<fs::File> {
    use rustix::fs::{FlockOperation, Mode, OFlags, flock, open};

    let fd = open(
        path,
        OFlags::CREATE | OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )
    .map_err(std::io::Error::from)
    .at(path)?;
    flock(&fd, FlockOperation::LockExclusive)
        .map_err(std::io::Error::from)
        .at(path)?;
    Ok(fd.into())
}

#[cfg(not(target_os = "linux"))]
fn lock() -> Result<fs::File> {
    Err(Error::invalid("firmware access requires Linux"))
}

impl Flash {
    pub(crate) fn open() -> Result<Self> {
        Ok(Self {
            programmer: programmer()?,
            _lock: lock()?,
        })
    }

    /// Read `regions` into a whole-flash image, leaving other regions unread.
    pub(crate) fn read(&self, regions: &[&str]) -> Result<Vec<u8>> {
        let dir = TempDir::new("tillyos-firmware")?;
        let file = dir.path().join("image.bin");
        let mut cmd = Cmd::new(FLASHROM).args(["-p", &self.programmer, "--fmap"]);
        for region in regions {
            cmd = cmd.args(["-i", region]);
        }
        cmd.arg("-r").arg(&file).run()?;
        fs::read(&file).at(&file)
    }

    /// Write `region` from a whole-flash image, verifying only that region.
    pub(crate) fn write(&self, image: &[u8], region: &str) -> Result<()> {
        let dir = TempDir::new("tillyos-firmware")?;
        let file = dir.path().join("image.bin");
        fs::write(&file, image).at(&file)?;
        Cmd::new(FLASHROM)
            .args(["-p", &self.programmer, "--fmap", "-i", region, "-N", "-w"])
            .arg(&file)
            .run()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use rustix::fs::{FlockOperation, flock};
    use rustix::io::Errno;

    #[test]
    fn lock_is_held_until_the_transaction_handle_is_dropped() -> Result<()> {
        let dir = TempDir::new("tillyos-flash-lock-")?;
        let path = dir.path().join("firmware.lock");
        let lock = lock_at(&path)?;
        let other = fs::File::open(&path).at(&path)?;
        assert_eq!(
            flock(&other, FlockOperation::NonBlockingLockExclusive),
            Err(Errno::WOULDBLOCK)
        );
        drop(lock);
        assert_eq!(
            flock(&other, FlockOperation::NonBlockingLockExclusive),
            Ok(())
        );
        Ok(())
    }
}
