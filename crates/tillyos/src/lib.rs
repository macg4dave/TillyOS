//! TillyOS: Debian Installer media for the Lenovo IdeaPad Slim 3 Chromebook
//! 14M868 (Magneton). Coordinates Debian and vboot tools; never touches block
//! devices. See docs/RUST.md for the standards this crate follows.

pub mod acquire;
pub mod board;
pub mod emulate;
pub mod error;
pub mod fdt;
pub mod fetch;
pub mod firmware_log;
pub mod fsutil;
pub mod gpt;
pub mod hardware;
pub mod initrd;
pub mod kernel;
pub mod media;
pub mod newc;
pub mod packages;
pub mod pin;
pub mod policy;
pub mod process;
pub mod repo;
pub mod smoke;
pub mod target;
pub mod validate;
pub mod wireless;

pub use error::{Error, Result};
