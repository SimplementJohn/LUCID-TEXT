//! Every call to the system the interface needs, behind safe functions. Windows and Linux have the same functions.

mod address;

pub mod files;
pub mod i18n;
pub mod print;

#[cfg(windows)]
pub mod glass;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
pub mod single_instance;
#[cfg(windows)]
pub mod window;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{glass, install, single_instance, window};
