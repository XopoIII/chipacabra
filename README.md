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
- Checks the providers you already use: `winget` today, `brew` later, plus GitHub
  Releases for everything else.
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

## Building

Rust 1.98 or newer:

```sh
cargo build
```

## Status

Early. The Windows scanner, the `winget` provider, the GitHub Releases provider and
the TUI work; the macOS side comes next.

## Layout

```
crates/chipacabra-core    # scanning, matching, providers, profile
crates/chipacabra-cli     # the `cpc` binary
configs/apps.example.toml # example profile; the real apps.toml stays private
```

## License

MIT OR Apache-2.0. See `LICENSE-MIT` and `LICENSE-APACHE`.
