# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)

## chipacabra v0.18.0

Linux support release.

### Highlights

- Linux host support: XDG desktop-entry scanner, Flatpak and Snap inventory, system
  packages from `apt`, `dnf`, `pacman` and `zypper` in a separate **System packages**
  category, language ecosystems and GitHub Releases with mandatory SHA-256 checksums.
- Linux providers install `.deb`/`.rpm` packages through the distribution manager and
  AppImages, archives, `.sh` installers and binaries into `~/.local`. chipacabra never
  runs as root: privileged commands use `sudo` (after a terminal prompt) or `pkexec`.
- Linux leftovers, cache maintenance actions, `cpc doctor` checks, a systemd user timer
  for `cpc schedule`, the TUI **System** tab and the desktop GUI.
- GitHub Releases now publish Linux x64 CLI and GUI archives plus a `.deb`, and
  `scripts/install.sh` installs on Linux as well.

### Important

- Linux has no platform signature check for downloaded GitHub assets, so a matching
  SHA-256 is required; distribution packages rely on their repository signatures.
- The macOS app is ad-hoc signed only and the Windows installer is not code-signed or
  notarized, so Gatekeeper and SmartScreen may warn. Nothing is automatically updated by
  the installer.
