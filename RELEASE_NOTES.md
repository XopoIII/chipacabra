# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.13.0

WSL2 apps, progress and cleanup, smoother batch uninstall dialogs, and more reliable WSL2,
winget and pip updates.

### Highlights

- The Apps tab now has a WSL2 section listing installed packages per distribution from OS
  package managers and global ecosystems, with manager, versions and offered updates;
  packages can be selected for batch uninstall.
- WSL2 updates report download and installation stages with transfer speed, and the
  Cleanup tab offers WSL2 cache and unused-package cleanup for APT, DNF, Pacman, Zypper,
  npm, pip, Cargo, gem and Go.
- Batch uninstall dialogs keep their card height and scroll instead of collapsing into
  empty bars.
- WSL2 pip checks ignore distribution-managed Python packages and WSL2 npm updates pin
  the compatible version, so updates no longer fail with RECORD or EBADENGINE errors.
- Diagnostics decode UTF-16 console output so `wsl.exe --status` is readable; winget,
  registry scanning and Roblox handle duplicate versions and user-scope packages better.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
