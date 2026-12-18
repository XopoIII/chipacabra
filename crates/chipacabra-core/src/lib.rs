//! Core domain logic for chipacabra.
//!
//! The crate is UI-agnostic: it scans the machine, matches installed software to
//! update providers and produces an update plan. Frontends (CLI, TUI, GUI) only
//! render the results and send commands back.

pub mod cache;
pub mod config;
pub mod icon;
pub mod leftovers;
pub mod matching;
pub mod model;
pub mod oplog;
pub mod ops;
pub mod providers;
pub mod scan;
pub mod uninstall;
pub mod verify;
pub mod version;
#[cfg(windows)]
pub mod wsl;
