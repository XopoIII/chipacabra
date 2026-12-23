# chipacabra documentation

English · [Russian](ru/README.md) · [Chinese](zh/README.md)

- [`cli.md`](cli.md) — the `cpc` commands, flags, output formats, the TUI key map and
  where logs are written.
- [`profile.md`](profile.md) — the private `apps.toml` profile: fields, pinning, asset
  selection, silent arguments, SHA-256 and `learn`.
- [`providers.md`](providers.md) — what the scanners find and how the `winget`, `wsl`,
  `linux`, `flatpak`, `snap`, `brew`, Mac App Store, Sparkle and GitHub Releases
  providers check and verify updates.
- [`gui.md`](gui.md) — the Tauri/Solid desktop window, building it, WSL and Linux system
  sections and uninstall previews on Windows, macOS and Linux.
- [`wsl.md`](wsl.md) — WSL2 distribution discovery, `apt`/`dnf`/`pacman`/`zypper`,
  non-interactive root upgrades and error handling.
- [`security.md`](security.md) — installer verification, temporary files, the profile as
  executable input and how to report a vulnerability.
- [`development.md`](development.md) — building, tests, lint gates, project layout and
  the hard rules of the codebase.
- [`faq.md`](faq.md) — short answers about platforms, releases, crates.io, profiles and
  verification.

Russian translations live in [`docs/ru/`](ru/README.md), Simplified Chinese translations
in [`docs/zh/`](zh/README.md). The English pages are canonical: a translation that drifts
from them is a bug.
