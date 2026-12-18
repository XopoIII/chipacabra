# FAQ

English · [Russian](ru/faq.md) · [Chinese](zh/faq.md)

## What platforms are supported?

Windows (including packages inside WSL2 distributions) and macOS. The core builds on
Linux for tests, but Linux has no scanner or providers yet: scanning returns an empty
list and there are no native providers.

## Why is it "personal-first"?

It was built for one Windows PC and one MacBook. There is no support promise and no
roadmap commitment. The `apps.toml` profile describes personal machines and is never
part of the repository.

## Are there signed releases or installers?

Not yet. Builds are not code-signed or notarized, and the GitHub releases currently carry
no binary assets. Build the CLI and the GUI from source.

## Why does `cargo install chipacabra-cli` install an older version?

The crate on crates.io may lag behind the repository while releases are tagged. For the
current code, install from a checkout with `cargo install --path crates/chipacabra-cli`
or build with `cargo build --release`.

## Do I need to write rules for every app?

No. `winget`, `wsl`, `brew`, `appstore` and `sparkle` discover updates on their own.
Rules are only needed for `github` Releases mappings and for pins/silent arguments. Use
`cpc learn` to create GitHub rules.

## How are installers verified?

SHA-256 when a checksum is known, then Authenticode on Windows or codesign + Gatekeeper
on macOS, plus Sparkle EdDSA signatures for Sparkle updates. Unverifiable files are
deleted and refused. Full details are in [Security and trust](security.md).

## What happens to my profile when I run `learn`?

`learn` merges into an existing GitHub rule with the same name: omitted `--asset` or
`--silent-args` keep their old values, while `pin` and `sha256` are always preserved.

## Why is a WSL package not uninstalled from the GUI?

WSL packages belong to a Linux distribution and are upgraded through its package
manager (`apt`, `dnf`, `pacman`, `zypper`) as root. The GUI shows them separately and
offers updates only; remove them inside the distribution.

## What are Leftovers?

Orphaned Windows uninstall entries whose files are gone, and broken `.lnk` shortcuts in
the Start menu or on the desktop. They are excluded from updates and can be cleaned from
the GUI's Leftovers section or seen in `cpc check` output.

## What is the macOS uninstall preview?

Before removing a macOS application, chipacabra lists discovered leftovers (caches,
preferences, containers, launch agents/daemons, receipts, temp files, privacy
permissions and more) with sizes and risk flags. Only selected items are removed, with
one administrator prompt when system folders are involved.
