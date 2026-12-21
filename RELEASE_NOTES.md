# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.8.1

Background WSL2 checking with a detailed progress window, smoother post-update lists
and more reliable Windows updates and uninstall cleanup.

### WSL2 and GUI

- WSL2 checks now run in the background after the host application list loads, so the
  window is immediately usable and does not wait for WSL2 packages. Stale background
  results are discarded when a refresh starts.
- The footer shows a rotating WSL2 progress loader, even when Windows animations are
  disabled, with the current stage and percentage. Clicking it opens a detailed progress
  dialog with stage history and errors.
- Successfully updated host applications move directly into **Up to date** with their new
  version, display name and source instead of disappearing until the next refresh.

### Windows updates and uninstall

- Elevated Windows uninstalls no longer report failure when the uninstaller writes to
  stderr but exits with code 0, and registry cleanup treats an already-removed key as
  success; path cleanup retries briefly for asynchronous NSIS uninstallers.
- Elevated PowerShell helpers launch hidden, so uninstall and package-manager updates no
  longer flash a console window.
- Chocolatey MSI updates (including `nodejs`/`nodejs.install`) pass Restart Manager
  properties so Windows Installer does not stall for up to a minute waiting to restart
  processes it cannot restart. The footer also shows an animated spinner while updates or
  uninstalls are running.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
