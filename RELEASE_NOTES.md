# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)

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
