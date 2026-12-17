# chipacabra

[English](README.md) | [Русский](README.ru.md)

A personal-first software updater for Windows and macOS.

> [!NOTE]
> This is a personal project by [@Xopoiii](https://github.com/Xopoiii), built for my own
> machines first. No support promise, no roadmap commitment, no signed public releases
> yet. Use it with caution.

## What it does

- Scans what is actually installed: the Windows uninstall registry, the common
  install directories and AppX/MSIX packages, including software installed by hand
  outside package managers.
- Checks the providers you already use: `winget` on Windows, `brew` on macOS,
  plus GitHub Releases for everything else.
- Shows one update list and applies the updates you select, from the CLI or the
  interactive TUI.
- Verifies downloaded installers (SHA-256 and Authenticode on Windows) and refuses
  to run anything it cannot verify.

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
install directory, matching temp files and shortcuts). It needs Node.js 22.12
or newer:

```sh
cd crates/chipacabra-gui/ui
npm install
npm run tauri -- dev                    # development
npm run tauri -- build --no-bundle      # release binary in ../target/release
```

## Building

Rust 1.98 or newer:

```sh
cargo build
```

## Status

Early. The Windows and macOS scanners, the `winget` and `brew` providers, the
GitHub Releases provider, the TUI and the Tauri/Solid GUI work.

## Layout

```
crates/chipacabra-core    # scanning, matching, providers, profile
crates/chipacabra-cli     # the `cpc` binary
crates/chipacabra-gui     # Tauri v2 host + SolidJS 2 frontend in `ui/`
configs/apps.example.toml # example profile; the real apps.toml stays private
```

## License

MIT OR Apache-2.0. See `LICENSE-MIT` and `LICENSE-APACHE`.
