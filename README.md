# chipacabra

A personal-first software updater for Windows and macOS.

> [!NOTE]
> This is a personal project by [@Xopoiii](https://github.com/Xopoiii), built for my own
> two machines first. There is no support promise, no roadmap commitment and no signed
> public releases yet. Use it with caution.

## What it aims to do

- Scan what is actually installed, including software installed by hand from `.exe` and
  `.dmg` files that package managers do not know about.
- Check the package managers you already have (`winget`, `brew`) plus GitHub Releases for
  everything else.
- Show one update list and apply the selected updates with one confirmation.
- Stay small: a Rust core with a thin frontend, not an Electron shell.

## Status

Early skeleton. The core crate exposes the domain types, the profile format and the
provider trait; scanners and providers land next.

## Layout

```
crates/chipacabra-core   # scanning, matching, providers, profile
crates/chipacabra-cli    # the `chipacabra` binary (CLI now, TUI later)
configs/apps.example.toml # example personal profile; the real apps.toml stays private
```

## Building

Requires Rust 1.98 or newer.

```sh
cargo build
cargo run -- scan
```

## License

MIT OR Apache-2.0. See `LICENSE-MIT` and `LICENSE-APACHE`.
