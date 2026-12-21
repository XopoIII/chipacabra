# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.7.0

Accurate source coverage, winget and Microsoft Store source discovery and GUI polish
across Windows and macOS.

### Sources and unmanaged apps

- **No update source** no longer repeats apps that are already in updates, skipped or up
  to date: coverage is computed after all providers run, matches normalized duplicate
  names such as `PowerShell` and `PowerShell 7.6.x`, ignores source-less ARP entries and
  filters inbox Microsoft AppX components.
- Fixed `winget` table parsing when wide columns collapse to single spaces (restoring
  rows such as Google Chrome) and parsing of `winget list` rows with an Available column.
- Explicit `winget` and `msstore` profile rules now check their package directly with
  `winget show`, so installed apps that the winget upgrade table does not discover can
  still be managed.
- **Find source** searches winget and Microsoft Store packages alongside GitHub, shows
  package candidates with source and version, saves the selected rule and checks the app
  immediately. Package candidates remain available when GitHub search fails.
- Unmanaged driver and OS-component rows now explain how to update them: Windows Update
  or OEM support for Realtek/Intel drivers, NVIDIA App or nvidia.com/drivers, Steam for
  Steam content, Microsoft Store/Windows Update/Office Click-to-Run/Edge updater for
  system components.

### Desktop GUI and Windows runtime

- **No update source** is now a collapsible section matching WSL, Up to date, Skipped,
  Leftovers and Activity.
- Footer diagnostics, refresh and settings buttons are now identical 32x32 controls with
  matching icons, hover style and even spacing; footer padding is symmetric.
- Fixed Windows development/runtime issues: the `providers::macports` module is available
  on all platforms with macOS-only helpers gated, the `lucide-solid` compatibility shim
  emits a Windows file URL for Vite/Solid, and leftover autostart scanning uses
  `map_or_else`.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
