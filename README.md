# chipacabra

[English](README.md) | [Русский](README.ru.md)

A personal-first software updater for Windows and macOS.

> [!NOTE]
> This is a personal project by [@Xopoiii](https://github.com/Xopoiii), built for my own
> machines first. No support promise, no roadmap commitment, no signed public releases
> yet. Use it with caution.

## What it does

- Scans what is actually installed: the Windows uninstall registry, the common
  install directories and AppX/MSIX packages on Windows; on macOS `.app` bundles
  found on disk, through Spotlight and `system_profiler`, plus Homebrew casks and
  formulae and installer receipts (`pkgutil`).
- Checks the providers you already use: `winget` on Windows and `wsl` for packages
  inside WSL2 distributions (`apt`, `dnf`, `pacman`, `zypper`); on macOS `brew`,
  the Mac App Store (iTunes Search API), Sparkle appcasts and GitHub Releases;
  plus GitHub Releases for everything else.
- Shows one update list and applies the updates you select, from the CLI or the
  interactive TUI. The GUI shows native application icons and previews every
  leftover before uninstalling.
- Verifies downloaded installers (SHA-256 and Authenticode on Windows; codesign,
  Gatekeeper and Sparkle EdDSA signatures on macOS) and refuses to run anything
  it cannot verify.

## Usage

```sh
cargo install chipacabra-cli            # installs the `cpc` command
cpc scan                                # list installed applications
cpc check                               # updates from every configured provider
cpc tui                                 # pick and install updates interactively
cpc upgrade --id 7zip.7zip              # install one update
cpc learn "Krita"                       # search GitHub for the app's repository
cpc learn "Krita" KDE/krita --asset=-setup.exe
```

From a checkout, `cargo run -- <command>` works the same way.

Rules live in a private `apps.toml` (see `configs/apps.example.toml`); `--profile`
points at another file.

### GUI

The desktop window follows the system light/dark theme and takes the Windows 11
Start menu as its visual reference. Updates are shown as a horizontal list with
installed and available versions (build metadata after `+` is hidden in the row
and kept in the tooltip) and their release dates when the provider knows them;
each row also has an uninstall action that
removes the app and its leftovers (AppX/MSIX packages via `Remove-AppxPackage`,
desktop apps via their uninstaller, then the leftover uninstall registry key,
install directory, matching temp files and shortcuts). On macOS the uninstall
action opens a preview of caches, preferences, containers, launch agents/daemons,
installer receipts, temp files and privacy permissions; selected items are
removed, with one administrator prompt when system folders are involved. Updates
inside WSL2 distributions appear in a separate, collapsed-by-default secondary
section per distribution with its own update action; WSL packages are upgraded
non-interactively as root through `wsl.exe` and cannot be uninstalled from the GUI.
Orphaned uninstall entries whose files are gone and broken shortcuts are listed
in a Leftovers section for cleanup, and are excluded from the update list. It
needs Node.js 22.12 or newer:

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # development
./ui/node_modules/.bin/tauri build      # .app in target/release/bundle/macos
```

On macOS the window uses the native overlay titlebar. The profile is read from a
local `apps.toml` when one exists, otherwise from
`~/Library/Application Support/dev.chipacabra.gui/apps.toml` (useful for the
bundled app launched from Finder).

## Building

Rust 1.98 or newer:

```sh
cargo build
```

## Status

Early. The Windows and macOS scanners, the `winget`, `wsl`, `brew`, Mac App Store,
Sparkle and GitHub Releases providers, the TUI and the Tauri/Solid GUI work.
Builds are not code-signed or notarized yet.

## Layout

```
crates/chipacabra-core    # scanning, matching, providers, profile
crates/chipacabra-cli     # the `cpc` binary
crates/chipacabra-gui     # Tauri v2 host + SolidJS 2 frontend in `ui/`
configs/apps.example.toml # example profile; the real apps.toml stays private
```

## License

MIT OR Apache-2.0. See `LICENSE-MIT` and `LICENSE-APACHE`.
