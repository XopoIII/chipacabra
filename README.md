# chipacabra

A personal-first software updater for Windows and macOS. [Русский](README.ru.md)

> [!NOTE]
> This is a personal project by [@Xopoiii](https://github.com/Xopoiii), built for my own
> machines first. No support promise, no roadmap commitment, no signed public releases
> yet. Use it with caution.

## What it does

- Scans what is actually installed: the Windows uninstall registry and the common
  install directories, including software installed by hand outside package managers.
- Checks the providers you already use: `winget` today, `brew` later, plus GitHub
  Releases for everything else.
- Shows one update list and applies the updates you select.

## Usage

```sh
cargo run -- scan                     # list installed applications
cargo run -- check                    # updates from every configured provider
cargo run -- upgrade --id 7zip.7zip    # install one update
cargo run -- learn "Krita" KDE/krita --asset=-setup.exe
```

Rules live in a private `apps.toml` (see `configs/apps.example.toml`); `--profile`
points at another file.

## Building

Rust 1.98 or newer:

```sh
cargo build
```

## Status

Early. The Windows scanner, the `winget` provider and the GitHub Releases provider
work; the TUI and the macOS side come next.

## Layout

```
crates/chipacabra-core    # scanning, matching, providers, profile
crates/chipacabra-cli     # the `chipacabra` binary
configs/apps.example.toml # example profile; the real apps.toml stays private
```

## License

MIT OR Apache-2.0. See `LICENSE-MIT` and `LICENSE-APACHE`.
