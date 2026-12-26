# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)

## chipacabra v0.22.0

New pixel-art Chupacabra mascot and selectable icon colors across GUI, TUI, tray and CLI.

### Highlights

- **Pixel-art Chupacabra mascot:** one canonical `13x12` pixel matrix drives crisp nearest-neighbor app icons (`.icns` with Apple `824/1024` squircle safe area, `.ico` and PNGs with `896/1024` Windows/Linux safe area), SVG brand marks, documentation site assets and Unicode half-block terminal art.
- **Selectable icon color everywhere:** pick `Auto` (theme-adaptive monochrome), `Mint`, `Coral` or `Blue` from GUI or TUI Settings to update the GUI sidebar, macOS Dock and menu bar, Windows/Linux tray and window icon, TUI rail and CLI banners live.
- **Terminal pixel art:** `cpc tui`, `cpc` and `cpc doctor` render the pixel Chupacabra directly in the terminal with truecolor, 16-color ANSI or monochrome half-blocks.
- **Pending-reboot system updates:** staged macOS updates, Windows updates with `RebootRequired`, and Linux `fwupd` firmware awaiting reboot are explicitly labeled **Restart pending** across GUI, TUI and CLI, excluded from selection, and protected against accidental re-installation.

## chipacabra v0.21.0

Concurrent cleanup and uninstall without blocking unrelated updates.

### Highlights

- Read-only UI remains available during updates, uninstalls and cleanup: tabs, selection, filters and Inspector.
- Unrelated applications and leftovers can be removed while an update batch is running.
- Backend resource claims protect every queued update, overlapping paths, shared package managers and exclusive operations, with clear conflict errors.

### Important

- Operations touching the same application, the same filesystem path, the same package manager/cache or global system state still wait for the active operation to finish.
- Destructive actions are validated again by the backend, so stale UI state cannot bypass protection.

## chipacabra v0.20.1

Patch release fixing update detection for macOS system updates, Ruby gems and Homebrew failures.

### Fixes

- macOS system updates now show the installed macOS or Safari version and accept `softwareupdate` labels with non-breaking spaces, so macOS updates can be installed from chipacabra.
- Ruby default gems are parsed correctly, so `bundler` is no longer reported as failed after already reaching the offered version.
- Failed Homebrew upgrades include stdout diagnostics, exposing conflicting files behind link errors.

## chipacabra v0.20.0

System updates section, startup self-update and refreshed dependencies.

### Highlights

- **System section:** a separate top-level **System** tab in the TUI and desktop GUI lists operating-system updates: Windows Update (software updates and drivers), macOS `softwareupdate`, Linux distribution packages and firmware (`fwupd`), and Flatpak runtimes. System rows can be installed but cannot be skipped or uninstalled.
- **Self-update:** the TUI checks for `cpc` updates at startup and offers a self-update modal (`U` or Settings) with progress. The desktop app checks on start, shows an update banner with download progress, updates an installed `cpc` CLI from Settings, and supports self-update on Linux through the signed release manifest.
- **Linux self-update:** `cpc self-update` now supports Linux; the signed manifest includes Linux CLI and desktop assets.
- **Dependencies:** Rust dependencies in both workspaces and npm packages in the desktop GUI were updated to the latest versions.

### Important

- Some OS updates need a restart after installation; chipacabra never restarts the machine automatically.
- Windows Update and `softwareupdate` installs can take several minutes without per-step progress.

## chipacabra v0.19.1

Patch release with CI and test fixes; user-facing behavior is unchanged.

### Fixes

- Linux clippy and tests fixed in leftover code (`leftovers/assess.rs`, `leftovers/orphans.rs`).
- Windows self-update archive test now uses the expected binary name (`self_update/archive.rs`).
- macOS arm64 CI now runs on `macos-15`.
- Updated GUI development tooling to override the vulnerable `parse5` dependency.

### Important

- No user-facing behavior changed. This release is rebuilt from the green `main` after v0.19.0.

## chipacabra v0.19.0

Signed self-update, publisher continuity, safer cleanup, update policy and advisory lookup.

### Highlights

- **Signed self-update:** `cpc self-update` checks a Minisign-signed release manifest, verifies the archive SHA-256 and `--version` smoke test, and replaces the CLI atomically. The desktop app can check and install updates through the signed Tauri updater endpoint in Settings.
- **Publisher continuity:** downloaded installers and bundles are checked against the publisher identity of the installed application and a local trust ledger (`trust.json`); a changed publisher or weaker cryptographic evidence is refused unless manually confirmed with `--allow-publisher-change` / `--allow-weaker-evidence`.
- **Safer cleanup:** failed quarantines and registry exports now keep the original item instead of deleting it; orphan folders with documents, databases or nested executables are marked `risky` and never bulk-selected; symlinks are ignored.
- **Update policy:** optional `[policy]` supports `auto_cooldown_days`, `auto_major_upgrades` and `security_advisories`; Sparkle appcast parsing handles critical updates, minimum auto-update versions, publication dates and phased rollouts.
- **OSV advisories:** when `security_advisories = true`, outdated ecosystem packages are compared on OSV.dev; `cpc show` reports fixes, remaining and newly introduced advisories, and automatic installs can bypass cooldown for a clean security fix.
- **Source learning:** `learn` reads `provider: github` hints from bundled `app-update.yml` metadata, validates the repository and requires a compatible release asset.
- **Faster checks:** independent GitHub rules and Sparkle feeds are fetched in parallel with deterministic result ordering.

### Important

- The desktop app remains ad-hoc signed on macOS and unsigned on Windows, so Gatekeeper and SmartScreen may still warn; update signatures are verified independently of OS code signing.
- OSV advisory lookup is opt-in and sends exact package names/versions to `osv.dev` when enabled.
- Existing profiles keep legacy behavior unless the new `[policy]` options are set.
- The CLI release manifest signing key is stored in GitHub Actions secrets; losing it prevents updating existing installations.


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
