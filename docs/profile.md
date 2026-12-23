# Profile (`apps.toml`)

English · [Russian](ru/profile.md) · [Chinese](zh/profile.md)

The profile is machine-local state: it lists explicit rules for applications and is
never committed to the repository. It lives at `apps.toml` in the current directory or
at the path passed with `--profile`. The GUI reads a local `apps.toml` when one exists,
otherwise `~/Library/Application Support/dev.chipacabra.gui/apps.toml` on macOS.

A profile pulled from someone else's repository is executable input: treat it like code.

## Schema

```toml
[[apps]]
name = "7-Zip"
provider = "winget"
id = "7zip.7zip"

[[apps]]
name = "ripgrep"
provider = "github"
id = "BurntSushi/ripgrep"
asset = "-x86_64-pc-windows-msvc.zip"
silent_args = "/S"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

[[apps]]
name = "Some Tool"
provider = "github"
id = "owner/repo"
pin = "1.2.3"

[[apps]]
name = "Krita"
provider = "winget"
id = "KDE.Krita"
skip = ["6.0.0"]
auto = true

[[apps]]
name = "gopls"
provider = "github"
id = "golang/tools"
distro = "Ubuntu"
asset = "linux-amd64.tar.gz"
silent_args = "/usr/local"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
```

| Field | Required | Meaning |
| --- | --- | --- |
| `name` | yes | Display name of the installed application, as printed by `scan` (or the package name inside a WSL distribution). Matching is by normalized name. |
| `provider` | yes | Provider identifier: `winget`, `msstore` or `github`. Other providers (`wsl`, `linux`, `flatpak`, `snap`, `brew`, `appstore`, `sparkle`) and language ecosystems (`npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`) work without profile rules. |
| `id` | yes | Provider-specific identifier: the winget package id, Microsoft Store product id, or `owner/repo` for GitHub. |
| `pin` | no | Pinned version. While set, updates for this rule are skipped. |
| `asset` | no | Substring of the GitHub release asset name to install, for example `-setup.exe`. |
| `assets` | no | Per-platform overrides, for example `assets = { "macos-aarch64" = "macos-arm64", "windows-x86_64" = "win-x64.exe" }`. The lookup tries `os-arch`, then `os`, then legacy `asset`. |
| `silent_args` | no | Arguments passed to the installer for a silent install; split with Windows quoting rules. For WSL archives this is the extraction directory (default `/usr/local`); on a Linux host archives extract into `silent_args` or `~/.local/opt/<name>`; for `.sh` assets these are the script arguments. |
| `sha256` | no | Expected SHA-256 of the downloaded asset, hex or prefixed with `sha256:`. Required for Linux host and WSL installs unless GitHub publishes an asset digest. |
| `skip` | no | Offered versions to skip until a different version is released; compared as versions (`v1.0` equals `1.0`). |
| `auto` | no | `true` lets unattended runs (`cpc upgrade --auto`, `cpc auto --mode auto`) install this rule's updates. Default `false`. |
| `distro` | no | WSL distribution the rule targets for GitHub Releases; absent means the host (Windows, macOS or Linux). |

A rule is identified by `name` + `provider` + `distro`; saving the same combination
replaces the rule. An example profile with comments is in
[`configs/apps.example.toml`](../configs/apps.example.toml).

## Automatic update policy

Optional top-level `[policy]` controls unattended `auto = true` installs only; manual
`cpc upgrade --all`/`--id` and GUI choices are never restricted.

```toml
[policy]
auto_cooldown_days = 7         # omit or 0 to disable
auto_major_upgrades = false    # omit to keep legacy behaviour (major auto allowed)
security_advisories = true     # opt-in OSV advisory lookup
```

- `auto_cooldown_days`: releases younger than this many days are skipped by automatic
  runs when their release date is known (GitHub Releases, winget, Microsoft Store, Mac
  App Store, Windows drivers and Sparkle). A security fix that closes a known advisory
  without introducing another, or a Sparkle critical update, bypasses the cooldown.
- `auto_major_upgrades = false`: a newer major version is not installed automatically
  (manual installs still work). Unknown versions keep legacy behaviour.
- Sparkle appcasts also contribute `minimumAutoupdateVersion` and phased-rollout delays
  for automatic runs; critical updates bypass the cooldown/rollout only.
- Missing release dates are treated as legacy allowed, not as a guarantee.

## How rules are used

- **`winget`**: a rule with `pin` hides that package id from `check`; matching is
  case-insensitive. Discovered upgrades come from `winget upgrade`; explicit rules also
  map installed applications that winget does not list there by checking their package
  id with `winget show`.
- **`msstore`**: an explicit rule maps an installed application to a Microsoft Store
  product id; its latest compatible package version comes from the public Microsoft
  Store display catalog (falling back to `winget show --source msstore`) and the update
  is installed with `winget install --source msstore`.
- **`github`**: the provider only runs when at least one rule has `provider = "github"`.
  The rule's `name` must match an installed app; pinned rules are skipped. The release is
  compared with the installed version, and the newest release wins when the version is
  newer or the installed version is unknown. A rule without `distro` targets the host;
  a rule with `distro = "<name>"` targets an installed ecosystem package inside that WSL
  distribution.
- **`brew`**: pinned formulae and casks reported by `brew outdated --json=v2 --greedy`
  are skipped; casks are matched to scanned `.app` bundles by compact name.
- **Any provider**: `skip` withholds the listed offered versions, matched by rule name
  or package id; a newer version is offered again. `cpc skip <package>` and the GUI/TUI
  skip actions append to this list, `cpc unskip <package>` clears it. During sync the
  skip lists from both machines are unioned.
- **Unattended runs**: `auto = true` marks a rule as safe to install without asking in
  `cpc upgrade --auto` and `cpc auto --mode auto`. Any provider works (for provider-
  discovered updates, add a rule with the matching `name` or `id`); rules without
  `auto` are never installed unattended. Everything still goes through the normal
  verification and skip rules.

## Asset choice and verification

For a GitHub release, the provider keeps only installer assets for the current platform
(`.exe`/`.msi` on Windows; `.dmg`/`.pkg`/`.zip` on macOS; Linux packages and archives on
Linux). If `assets` has an entry for the current `os-arch` or `os`, its substring selects
the asset; otherwise legacy `asset` applies. Without a pattern the provider prefers the
current CPU architecture (`arm64`/`aarch64` or `x64`/`x86_64`, with universal builds
accepted) and then the usual MSI, macOS archive or Linux package order. A synced rule can
therefore carry Windows, macOS and Linux assets without breaking any machine.
For a rule with `distro`, asset selection uses Linux packages and archives (`.deb`,
`.rpm`, `.tar.gz`/`.tgz`/`.tar.xz`, `.zip`, `.AppImage`, `.sh`) unless an explicit
`asset`/`assets` pattern matches another file. The SHA-256 is mandatory for Linux host and
WSL installs (rule `sha256` or GitHub asset digest). On a Linux host `.deb`/`.rpm`
packages install through the distribution manager with administrator rights, while
AppImages, archives, `.sh` installers and binaries install per-user under `~/.local`;
inside WSL the asset is installed as root as described in [WSL2 updates](wsl.md). Generic
Linux distributions have no platform signature check, so the checksum is the trust anchor.

The SHA-256 comes from `sha256` in the rule or the asset digest GitHub publishes; the
installer runs only when it matches. On Windows and macOS the file must then pass platform
signature verification before execution; on Linux the mandatory SHA-256 is the trust
anchor — see [Security and trust](security.md).

## Synchronising between machines

`cpc sync --remote <path>` merges the local profile with a shared copy stored in a folder
that already syncs between machines (iCloud Drive, OneDrive, Dropbox, Syncthing or a git
checkout). `CHIPACABRA_SYNC_PATH` can set the shared path instead of passing `--remote`.
`cpc sync --gist` (or `--id <gist-id-or-url>`) uses a private GitHub Gist instead; the
first run finds an existing private Gist with `chipacabra-apps.toml` and the
`chipacabra profile` description or creates one. The GUI Settings panel can enable,
link, sync now, or disconnect the same Gist, and the GUI/CLI/TUI pull before checks and
push after learned rules when sync is enabled. The Gist needs the `gist` token scope.

The merge is a three-way merge against the last merged snapshot remembered per machine
under `<cache>/chipacabra/profile-sync/`. Rules are identified by `name` + `provider` +
`distro`; additions on both machines are combined, fields changed on only one side are kept, and
deletions apply when the other side did not edit the rule. If both sides changed the
same field differently, sync stops with a conflict list and leaves both files untouched.
Skip lists from both sides are unioned; `auto` follows the usual one-sided merge.
If the shared file does not exist yet, it is created from the local profile.

## `learn` and merging

`cpc learn <name> [owner/repo]` writes a GitHub rule. When a rule with the same name and
provider already exists, `learn` merges into it: an omitted `--asset` or `--silent-args`
keeps the previous value, and `pin` and `sha256` are always preserved. An explicit
`--asset` (or the GUI asset picker) is stored in `assets` under the current `os-arch`
key without touching other platforms; automatic selection does not pin an asset. Without a
repository argument, `learn` searches GitHub and accepts only a confident, unambiguous
match; otherwise it lists candidates and asks for `owner/repo`. See
[CLI and TUI](cli.md#learn).
