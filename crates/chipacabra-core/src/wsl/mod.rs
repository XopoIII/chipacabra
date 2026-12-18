//! Updates for packages installed inside WSL2 distributions.
//!
//! WSL distributions are discovered from the per-user Lxss registry key.
//! Supported package managers are probed inside each distribution and queried
//! non-interactively through `wsl.exe`; installs run as root without a
//! password prompt.

mod distros;
mod exec;
mod managers;
mod provider;

pub use provider::Wsl;
