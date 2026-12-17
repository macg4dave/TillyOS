//! TillyOS: Debian Installer media for the Lenovo IdeaPad Slim 3 Chromebook
//! 14M868 (Magneton). Coordinates Debian and vboot tools; never touches block
//! devices. See docs/RUST.md for the standards this crate follows.

pub mod acquire;
pub mod apps;
pub mod board;
#[cfg(unix)]
pub mod dvd;
#[cfg(unix)]
pub mod emulate;
pub mod error;
pub mod fdt;
pub mod fetch;
pub mod firmware_log;
pub mod fsutil;
pub mod gpt;
#[cfg(unix)]
pub mod hardware;
#[cfg(unix)]
pub mod initrd;
pub mod kernel;
pub mod magneton_dtb;
#[cfg(unix)]
pub mod media;
pub mod newc;
pub mod packages;
pub mod pin;
pub mod policy;
pub mod process;
pub mod repo;
#[cfg(unix)]
pub mod smoke;
#[cfg(unix)]
pub mod target;
#[cfg(unix)]
pub mod validate;
#[cfg(unix)]
pub mod wireless;

pub use error::{Error, Result};
