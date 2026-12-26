# <img src="crates/chipacabra-gui/icons/icon.svg" width="40" height="40" alt="chipacabra icon" align="absmiddle">&nbsp;chipacabra

English · [Russian](README.ru.md) · [Chinese](README.zh.md)

[![Docs](https://img.shields.io/badge/docs-xopoiii.github.io%2Fchipacabra-a45a1a?style=flat-square)](https://xopoiii.github.io/chipacabra/)
[![Version](https://img.shields.io/badge/version-0.22.0-61afef?style=flat-square)](CHANGELOG.md)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-50a14f?style=flat-square)](LICENSE-MIT)

**A personal-first software updater for Windows, macOS and Linux.** Scans what is actually
installed, checks the update sources you already use, verifies every installer before
running it, and applies updates from the CLI (`cpc`), interactive TUI, or desktop GUI.

> [!NOTE]
> Personal project by [@Xopoiii](https://github.com/Xopoiii), built for my own machines
> first. No support promise, no signed binaries yet — prebuilt desktop app and CLI
> archives are published on GitHub Releases and the source is built as before; use with
> caution.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/gui-overview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/en/gui-overview-light.png">
    <img src="docs/screenshots/en/gui-overview-dark.png" width="840" alt="chipacabra desktop GUI — Updates and Inspector">
  </picture>
  <br>
  <sub>Desktop GUI (One Dark / One Light) — three-pane layout with native app icons, release notes, and package inspector</sub>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/tui-overview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/en/tui-overview-light.png">
    <img src="docs/screenshots/en/tui-overview-dark.png" width="840" alt="chipacabra interactive TUI — Updates and live Inspector">
  </picture>
  <br>
  <sub>Interactive TUI (<code>cpc tui</code>) — adaptive three-zone terminal layout with mouse &amp; keyboard support, live inspector, and Terminal / One Dark / One Light themes</sub>
</p>

<details>
<summary>More screenshots — Light theme, WSL2, Cleanup, Apps, and TUI views</summary>
<br>
<p align="center">
  <img src="docs/screenshots/en/gui-overview-light.png" width="48%" alt="Desktop GUI — One Light theme">
  <img src="docs/screenshots/en/gui-wsl2.png" width="48%" alt="Desktop GUI — WSL2 distribution updates">
  <br>
  <sub>GUI · One Light theme &nbsp;·&nbsp; GUI · WSL2 distributions (<code>apt</code>, <code>pacman</code>, global ecosystems)</sub>
</p>
<p align="center">
  <img src="docs/screenshots/en/gui-cleanup.png" width="48%" alt="Desktop GUI — Cleanup leftovers and source caches">
  <img src="docs/screenshots/en/gui-apps.png" width="48%" alt="Desktop GUI — Applications, WSL2 and Find source">
  <br>
  <sub>GUI · Leftovers, quarantine &amp; source caches &nbsp;·&nbsp; GUI · Up-to-date, WSL2 and unmanaged apps (<code>Find source</code>)</sub>
</p>
<p align="center">
  <img src="docs/screenshots/en/tui-cleanup.png" width="48%" alt="Interactive TUI — Cleanup and source maintenance">
  <img src="docs/screenshots/en/tui-apps.png" width="48%" alt="Interactive TUI — Applications and Inspector">
  <br>
  <sub>TUI · Leftovers &amp; source maintenance &nbsp;·&nbsp; TUI · Applications segmented view and Inspector</sub>
</p>
</details>

## Highlights

- **Real inventory & providers** — scans installed apps on Windows, macOS and Linux and
  checks `winget`, `roblox`, Scoop, Chocolatey, Microsoft Store, Windows Update drivers,
  Homebrew, MacPorts, Mac App Store, Sparkle, GitHub Releases, WSL2 distros, Linux
  distribution packages (`apt`, `dnf`, `pacman`, `zypper`), Flatpak, Snap, and global
  language ecosystems (`npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`).
  See [Scanning, providers and verification](docs/providers.md) and [WSL2 updates](docs/wsl.md).
- **Verified installers** — SHA-256 + Authenticode on Windows; codesign, Gatekeeper and
  Sparkle EdDSA on macOS; mandatory SHA-256 on Linux, where distribution packages rely on
  repository signatures. Unverifiable downloads are refused.
  See [Security and trust](docs/security.md).
- **Safe uninstall & cleanup** — previews leftovers before removal, moves cleaned items
  to quarantine (`cpc undo`), and detects orphaned entries, broken shortcuts, autostart
  junk and WSL leftovers (`cpc leftovers`).
- **System updates** — a separate **System** section in the TUI and desktop GUI for
  Windows Update, macOS `softwareupdate`, Linux distribution packages and firmware
  (`fwupd`), and Flatpak runtimes, alongside application updates.
- **Self-update** — automatic update check at startup and one-click download/install of
  a new `cpc` (CLI, TUI, Linux desktop) or desktop app release from the Minisign-signed
  manifest with SHA-256 verification and progress.
- **Automation & sync** — daily schedule (`cpc schedule`), diagnostics (`cpc doctor`),
  operation history (`cpc history`), and private `apps.toml` profile sync via path or
  private GitHub Gist (`cpc sync`).

## Quick start

Install the latest chipacabra desktop app and `cpc` CLI with one command.

macOS and Linux:

```sh
curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex
```

The install scripts verify both archives against `SHA256SUMS` before installing. On
macOS, `chipacabra.app` goes to `/Applications` (or `~/Applications` when `/Applications`
is not writable) and `cpc` goes to `~/.local/bin`. On Linux, `cpc` and the desktop GUI
go to `~/.local/bin` and a desktop entry is added under `~/.local/share/applications`.
On Windows, the desktop app is
installed per-user with Start menu and desktop shortcuts, and `cpc.exe` goes to
`%LOCALAPPDATA%\Programs\chipacabra` (added to the user `PATH`). After installing, the
script asks what to launch: the desktop app, `cpc tui`, or nothing. To pin a release or
change locations, set `CHIPACABRA_VERSION=vX.Y.Z`, `CHIPACABRA_INSTALL_DIR`,
`CHIPACABRA_APP_DIR` (macOS) or `CHIPACABRA_LAUNCH=gui|tui|none`; set
`CHIPACABRA_NO_LAUNCH=1` to skip the prompt. To inspect a script first, download it to a
file and run it.

Prebuilt archives can also be downloaded manually from
[GitHub Releases](https://github.com/Xopoiii/chipacabra/releases):

| Archive | Platform |
| --- | --- |
| `cpc-x86_64-pc-windows-msvc.zip` | Windows x64 CLI (`cpc.exe`) |
| `chipacabra-gui-x86_64-pc-windows-msvc-setup.exe` | Windows x64 desktop app |
| `cpc-aarch64-apple-darwin.tar.gz` | macOS Apple Silicon CLI (`cpc`) |
| `chipacabra-gui-aarch64-apple-darwin.tar.gz` | macOS Apple Silicon desktop app (`chipacabra.app`) |
| `cpc-x86_64-apple-darwin.tar.gz` | macOS Intel CLI (`cpc`) |
| `chipacabra-gui-x86_64-apple-darwin.tar.gz` | macOS Intel desktop app (`chipacabra.app`) |
| `cpc-x86_64-unknown-linux-gnu.tar.gz` | Linux x64 CLI (`cpc`) |
| `chipacabra-gui-x86_64-unknown-linux-gnu.tar.gz` | Linux x64 desktop app |
| `chipacabra-gui-x86_64-unknown-linux-gnu.deb` | Linux x64 desktop app (`.deb`) |

Compare each archive hash with the matching line in `SHA256SUMS` before extracting. The
archives, installers, checksums and install scripts carry GitHub build provenance
attestations (`gh attestation verify <archive> --repo Xopoiii/chipacabra`). They are not
code-signed or notarized yet, so SmartScreen and Gatekeeper may warn; the macOS app is
ad-hoc signed only, and the Linux archives and `.deb` packages are unsigned.

Building from source requires **Rust 1.98+** (and **Node.js 22.12+** for the desktop GUI).

```sh
# Install CLI (`cpc`) from source
cargo install --path crates/chipacabra-cli

cpc scan                  # list installed apps
cpc check                 # check all providers
cpc tui                   # interactive updater
cpc upgrade --all         # install available updates
cpc learn "Krita"         # find and add a GitHub/package source
```

**Desktop GUI** (Tauri v2 + SolidJS 2):

```sh
cd crates/chipacabra-gui/ui && npm install && cd ..
./ui/node_modules/.bin/tauri dev     # Windows: ui\node_modules\.bin\tauri.cmd dev
```

Private machine rules live in a git-ignored `apps.toml` (see
[`configs/apps.example.toml`](configs/apps.example.toml)).

## Documentation

Full guides in English, Russian and Simplified Chinese are published at
**[xopoiii.github.io/chipacabra](https://xopoiii.github.io/chipacabra/)**:

| Guide | Covers |
| --- | --- |
| [CLI & TUI](docs/cli.md) | `cpc` commands, flags, TUI keymap, scheduler, logs |
| [Desktop GUI & uninstall](docs/gui.md) | Window tour, Inspector, Settings/Gist sync, uninstall previews, Leftovers |
| [Profile (`apps.toml`)](docs/profile.md) | Rule schema, pinning, asset selection, `learn` merging |
| [Providers & verification](docs/providers.md) | Scanners, supported providers, signature & SHA-256 checks |
| [WSL2 updates](docs/wsl.md) | Distro discovery, OS managers, WSL ecosystems, GitHub rules |
| [Security & trust](docs/security.md) | Verification policy, threat model, [`SECURITY.md`](SECURITY.md) |
| [Development](docs/development.md) | Workspace layout, building, tests, lint gates |
| [FAQ](docs/faq.md) | Platforms, releases, crates.io, common questions |

Also: [Documentation index](docs/README.md) · [Changelog](CHANGELOG.md) · [Release notes](RELEASE_NOTES.md)

## License

Dual-licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
