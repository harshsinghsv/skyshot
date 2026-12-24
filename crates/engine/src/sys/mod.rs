//! Everything that differs between Windows, macOS and Linux. Each folder offers the same
//! functions, so the rest of the engine never asks which system it is on.

#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod system;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod system;

pub use system::*;
