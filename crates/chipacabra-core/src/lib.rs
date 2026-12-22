//! Core domain logic for chipacabra.
//!
//! The crate is UI-agnostic: it scans the machine, matches installed software to
//! update providers and produces an update plan. Frontends (CLI, TUI, GUI) only
//! render the results and send commands back.

pub mod automation;
pub mod blockers;
pub mod cache;
pub mod cancel;
pub mod config;
pub mod doctor;
pub mod download;
pub(crate) mod ecosystems;
pub mod elevate;
pub mod gist_sync;
pub mod github_auth;
pub mod github_device;
pub mod gui_settings;
pub mod i18n;
pub mod icon;
pub mod journal;
pub mod leftovers;
pub mod maintenance;
pub mod matching;
pub mod model;
pub mod oplog;
pub mod ops;
#[cfg(target_os = "macos")]
pub mod privilege;
pub mod progress;
pub mod providers;
pub mod quarantine;
pub mod scan;
pub mod state;
pub mod storage;
pub mod sync;
pub mod text;
pub mod uninstall;
pub mod verify;
pub mod version;
#[cfg(windows)]
pub mod wsl;
