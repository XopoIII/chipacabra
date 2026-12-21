# chipacabra

English · [Russian](README.ru.md) · [Chinese](README.zh.md)

[![Docs](https://img.shields.io/badge/docs-xopoiii.github.io%2Fchipacabra-a45a1a?style=flat-square)](https://xopoiii.github.io/chipacabra/)

**A personal-first software updater for Windows and macOS.** It scans what is actually
installed, checks the update sources you already use, verifies every installer before
running it and applies the updates you select from the CLI, the interactive TUI or the
desktop GUI.

> [!NOTE]
> This is a personal project by [@Xopoiii](https://github.com/Xopoiii), built for my own
> machines first. No support promise, no roadmap commitment, no signed public releases
> yet. Use it with caution.

## Screenshots

<p align="center">
  <img src="docs/screenshots/overview.png" width="285" alt="Update list">
  <img src="docs/screenshots/search.png" width="285" alt="Search beside the filter">
  <br>
  <sub>Update list · Search beside the filter</sub>
</p>
<p align="center">
  <img src="docs/screenshots/wsl2.png" width="285" alt="WSL2 package updates">
  <img src="docs/screenshots/leftovers.png" width="285" alt="Leftovers cleanup">
  <br>
  <sub>WSL2 package updates · Leftovers cleanup</sub>
</p>
<p align="center">
  <img src="docs/screenshots/loading.png" width="570" alt="Live check progress">
  <br>
  <sub>Full-width check progress with real stages and percentage</sub>
</p>

## What it does

- **Scans what is really installed.** On Windows: the uninstall registry (HKLM/HKCU,
  64- and 32-bit views), common install directories and AppX/MSIX packages. On macOS:
  `.app` bundles found on disk, through Spotlight and `system_profiler`, plus Homebrew
  casks and formulae and installer receipts (`pkgutil`).
- **Checks the providers you already use.** On Windows: `winget`, Roblox Player and
  Studio (`roblox`), Scoop, Chocolatey, the Microsoft Store (`winget --source msstore`),
  Windows Update drivers, GitHub Releases and
  packages inside WSL2 distributions (`apt`, `dnf`, `pacman`, `zypper`, global npm
  packages including every nvm Node version, Node via nvm, Cargo, pip/pipx, RubyGems, Go
  tools and GitHub Releases rules). On macOS: Homebrew, MacPorts,
  the Mac App Store (iTunes Search API), Sparkle appcasts, GitHub Releases and the same
  language ecosystems (`npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`).
- **Shows one update list.** Installed and available versions, release dates and release
  notes when the provider knows them, native application icons in the GUI, one action for
  the updates you select, skip-one-version and close-the-blocking-app retry. Apps no
  provider covers are listed with a **Find source** / `cpc learn` flow.
- **Runs on its own schedule when asked.** `cpc schedule enable --at 03:30 --mode notify`
  checks daily and sends a native notification; `--mode auto` installs only rules marked
  `auto = true` after the usual signature/SHA checks. `cpc doctor` reports tools, token,
  cache, last check and scheduler; `cpc history` shows recent operations.
- **Verifies every installer before running it.** SHA-256 and Authenticode on Windows;
  codesign, Gatekeeper and Sparkle EdDSA signatures on macOS. Anything that cannot be
  verified is refused with a reason.
- **Cleans up after uninstalls, safely.** Removes the app and its leftovers (registry key,
  install directory inside a safe root, temp files, shortcuts) into a quarantine folder
  with `manifest.json` and `.reg` exports; `cpc undo` restores the last cleanup. Orphaned
  uninstall entries, broken shortcuts, WSL packages and autostart entries pointing at
  missing programs get reasons, sizes and risk levels (`cpc leftovers`). WSL packages can
  also be uninstalled directly. Keep the profile in sync between machines with
  `cpc sync --remote <path>`.

## Quick start

Rust 1.98 or newer is required. From a checkout:

```sh
cargo build --release
./target/release/cpc --help
```

Or install the CLI command `cpc` from source:

```sh
cargo install --path crates/chipacabra-cli
```

`cargo install chipacabra-cli` also works from crates.io, but the published crate may
lag behind the repository. See the [FAQ](docs/faq.md) for details.

```sh
cpc scan                                # list installed applications
cpc check                               # updates from every configured provider
cpc tui                                 # pick and install updates interactively
cpc upgrade --id 7zip.7zip              # install one update
cpc upgrade --all                       # install every offered update
cpc learn "Krita"                       # search GitHub for the app's repository
cpc learn "Krita" KDE/krita --asset=-setup.exe
cpc sync --remote ~/iCloudDrive/chipacabra/apps.toml   # merge profile between machines
```

From a checkout, `cargo run -- <command>` works the same way. `--profile <path>` points
at another profile file instead of `apps.toml`.

## Profile

Rules live in a private `apps.toml` (see [`configs/apps.example.toml`](configs/apps.example.toml));
it describes your machines and is git-ignored. Providers that discover packages on their
own (`winget`, `roblox`, `wsl`, `brew`, `appstore`, `sparkle`) and language ecosystems (`npm`,
`nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`) need no rules; `github` rules map an
installed app (or a WSL `distro` ecosystem package) to a repository and optionally pin
it, pick an asset, pass silent arguments or require a SHA-256:

```toml
[[apps]]
name = "ripgrep"
provider = "github"
id = "BurntSushi/ripgrep"
asset = "-x86_64-pc-windows-msvc.zip"
```

The full schema and `learn` merge rules are in [Profile](docs/profile.md).

## Desktop GUI

The Tauri v2 + SolidJS GUI follows the system light/dark theme and takes the Windows 11
Start menu as its visual reference. Updates are rows with installed and available
versions, release dates and native icons; updates inside WSL2 distributions appear in a
separate collapsed section per distribution with their own update action. The uninstall
action previews every leftover first: on Windows the uninstaller command and cleanup
plan, on macOS caches, preferences, containers, launch agents/daemons, installer
receipts, temp files and privacy permissions. Orphaned uninstall entries and broken
shortcuts are listed in a Leftovers section for cleanup. The app also lives in the system
tray / menu bar with a live update counter and a **Quit chipacabra** menu item; closing
the window hides it there.

It needs Node.js 22.12 or newer:

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # development (macOS / Linux / Git Bash)
./ui/node_modules/.bin/tauri build      # macOS .app in target/release/bundle/macos
```

On Windows cmd or PowerShell use `ui\node_modules\.bin\tauri.cmd dev`. On macOS the
window uses the native overlay titlebar. The GUI profile is read from a local `apps.toml`
when one exists, otherwise from
`~/Library/Application Support/dev.chipacabra.gui/apps.toml` (useful for the bundled app
launched from Finder). See [Desktop GUI and uninstall](docs/gui.md) for the full tour.

## Security

chipacabra runs installers, which makes it equivalent in power to a downloader. Every
downloaded installer must pass SHA-256 (when a checksum is known), then platform
signature verification; unverifiable files are deleted and refused. Profiles pulled from
someone else's repository are executable input: treat them like code. See
[Security and trust](docs/security.md) and [`SECURITY.md`](SECURITY.md).

## Status

Early. The Windows and macOS scanners, the `winget`, `roblox`, `wsl`, `brew`, Mac App Store,
Sparkle and GitHub Releases providers, the language ecosystem providers (`npm`, `nvm`,
`cargo`, `pip`, `pipx`, `gem`, `go`), the TUI and the Tauri/Solid GUI work. Builds are
not code-signed or notarized yet and the GitHub releases carry no binaries; build from
source.

## Documentation

Full documentation is available in English, Russian and Simplified Chinese at
<https://xopoiii.github.io/chipacabra/>, and in the repository:

- [Documentation index](docs/README.md)
- [CLI and TUI](docs/cli.md)
- [Profile (`apps.toml`)](docs/profile.md)
- [Scanning, providers and verification](docs/providers.md)
- [Desktop GUI and uninstall](docs/gui.md)
- [WSL2 updates](docs/wsl.md)
- [Security and trust](docs/security.md)
- [Building and development](docs/development.md)
- [FAQ](docs/faq.md)
- [Changelog](CHANGELOG.md)
- [Release notes](RELEASE_NOTES.md)

## Building

Rust 1.98 or newer:

```sh
cargo build
cargo test
```

The GUI, its tests and all lint gates are described in
[Building and development](docs/development.md).

## Layout

```
crates/chipacabra-core    # scanning, matching, providers, profile
crates/chipacabra-cli     # the `cpc` binary
crates/chipacabra-gui     # Tauri v2 host + SolidJS 2 frontend in `ui/`
configs/apps.example.toml # example profile; the real apps.toml stays private
docs/                     # documentation (en, ru, zh)
site/                     # documentation site (Astro Starlight)
```

## License

MIT OR Apache-2.0. See `LICENSE-MIT` and `LICENSE-APACHE`.
