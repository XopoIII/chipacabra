# FAQ

English · [Russian](ru/faq.md) · [Chinese](zh/faq.md)

## What platforms are supported?

Windows (including packages inside WSL2 distributions), macOS and Linux (desktop
applications from XDG desktop entries, Flatpak, Snap, distribution packages from `apt`,
`dnf`, `pacman` and `zypper`, GitHub releases and language ecosystems).

## Why is it "personal-first"?

It was built for personal machines — a Windows PC, a MacBook and Linux desktops. There is no support promise and no
roadmap commitment. The `apps.toml` profile describes personal machines and is never
part of the repository.

## Are there signed releases or installers?

Not yet. GitHub Releases attach prebuilt `cpc` CLI archives and desktop GUI packages
(`chipacabra.app` for macOS, a per-user NSIS installer for Windows, and Linux archives plus a `.deb`) with `SHA256SUMS`
and GitHub build provenance attestations. Nothing is code-signed or notarized yet; the
macOS app is ad-hoc signed only and Linux archives are unsigned, so SmartScreen and
Gatekeeper may warn. Install with the
Quick start scripts or build from source.

## Why does `cargo install chipacabra-cli` install an older version?

The crate on crates.io may lag behind the repository while releases are tagged. For the
current code, install from a checkout with `cargo install --path crates/chipacabra-cli`
or build with `cargo build --release`.

## Do I need to write rules for every app?

No. `winget`, `wsl`, `linux`, `flatpak`, `snap`, `brew`, `appstore`, `sparkle` and the language ecosystems (`npm`,
`nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`) discover updates on their own, including
inside WSL2 distributions. Rules are only needed for `github` Releases mappings (host or
a WSL `distro`) and for pins/silent arguments. Use `cpc learn` to create GitHub rules.

## How are installers verified?

SHA-256 when a checksum is known, then Authenticode on Windows or codesign + Gatekeeper
on macOS, plus Sparkle EdDSA signatures for Sparkle updates. On Linux a matching SHA-256
is mandatory for downloaded GitHub assets, and distribution packages rely on their
repository signatures. Unverifiable files are deleted and refused. Full details are in
[Security and trust](security.md).

## Does chipacabra run as root on Linux?

No. chipacabra runs as a regular user and elevates only individual package-manager
commands: `sudo` after an interactive `sudo -v` prompt in a terminal, or `pkexec` on a
desktop. Running `cpc` itself as root is refused for privileged operations.

## What happens to my profile when I run `learn`?

`learn` merges into an existing GitHub rule with the same name: omitted `--asset` or
`--silent-args` keep their old values, while `pin` and `sha256` are always preserved.

## How are WSL packages uninstalled?

WSL packages belong to a Linux distribution and are removed through its package
manager (`apt`, `dnf`, `pacman`, `zypper`) as root or through its ecosystem tool (`npm`,
`nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`) as the default user. The preview shows the
command that will run inside the distribution. Only global packages are listed or
updated; project checkouts and local dependencies are left alone. GitHub-installed WSL
packages are managed manually. Removed packages whose configuration files remain (apt
`rc`) and orphaned dependencies are listed in Leftovers for cleanup.

## How are applications uninstalled on Linux?

Distribution packages are removed through the package manager that owns their desktop
entry or executable (`dpkg-query -S`, `pacman -Qo` or `rpm -qf`), Flatpak applications
with `flatpak uninstall`, and Snap packages with `snap remove`. Desktop entries and
binaries installed per-user under `~/.local` are moved to quarantine. Privileged
commands use `sudo` or `pkexec`; chipacabra itself never runs as root.

## What are Leftovers?

Orphaned Windows uninstall entries whose files are gone, broken `.lnk` shortcuts in the
Start menu or on the desktop, residual/orphaned packages inside WSL2 distributions, and
residual configuration or orphaned packages reported by Linux package managers.
They are excluded from updates and can be cleaned from the GUI's Leftovers section or
seen in `cpc check` output.

## How do I keep the profile in sync between my machines?

Keep any copy of `apps.toml` in a cloud-synced folder and run `cpc sync --remote <path>`
(or set `CHIPACABRA_SYNC_PATH`). Rules are three-way merged, so additions from both
machines are kept and conflicting edits are reported instead of overwritten.

## Do updates include drivers?

On Windows the `drivers` provider queries the Windows Update Agent for driver updates
served through Microsoft Update, compares them with the installed driver version and
installs selected ones through one elevation prompt. Uninstalling a driver row removes a
bound third-party driver package with `pnputil`, or hides the offer in Windows Update
when no installed package exists; removing a driver can disable the device until
Windows installs a driver again.

## What is the macOS uninstall preview?

Before removing a macOS application, chipacabra lists discovered leftovers (caches,
preferences, containers, launch agents/daemons, receipts, temp files, privacy
permissions and more) with sizes and risk flags. Only selected items are removed, with
one administrator prompt when system folders are involved.
