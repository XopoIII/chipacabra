# Scanning, providers and verification

English · [Russian](ru/providers.md) · [Chinese](zh/providers.md)

chipacabra splits the work in two: a scanner builds the inventory of installed
applications, then each provider checks that inventory for newer versions. Updates from
several providers are merged into one deterministic list.

## Windows inventory

- **Uninstall registry** under HKLM and HKCU, both the native and `WOW6432Node` views.
  Entries with `SystemComponent`, `ParentKeyName`, a patch `ReleaseType` or an empty name
  are skipped. The entry id is the normalized registry key path; MSI product codes are
  kept for uninstall and `learn`.
- **Install directories** (`Program Files`, `%LocalAppData%`) discover applications that
  have no uninstall entry.
- **AppX/MSIX packages** are read from the per-user AppModel repository and each
  package's `AppxManifest.xml`; framework and resource packages are skipped and
  unresolved `ms-resource:` names fall back to the package identity.
- Executable versions come from `pelite` first, with a `GetFileVersionInfo` fallback.
  String versions beat fixed versions because `VS_FIXEDFILEINFO` is often stale.
  Roblox entries whose `DisplayIcon` points at the bootstrapper use the sibling
  `Roblox*Beta.exe` product binary for executable metadata and version.
- Entries whose recorded install paths are all gone are marked orphaned and become
  cleanup leftovers rather than update candidates.

## macOS inventory

- `.app` bundles under `/Applications`, `~/Applications` and Setapp folders (up to three
  levels deep, hidden directories skipped), broadened by `system_profiler
  SPApplicationsDataType` and Spotlight (`mdfind`).
- Bundle metadata comes from `Info.plist` (XML or binary); helper bundles, updaters and
  components are filtered out, and system copies lose to user application copies.
- Homebrew casks and formulae, `pkgutil` installer receipts and App Store receipts enrich
  entries with provenance, cask tokens, App Store ids and bundle identifiers.
- Apps that select their Sparkle feed in code instead of `SUFeedURL` are matched by bundle
  id when `SUPublicEDKey` is present; Ghostty (`com.mitchellh.ghostty`) uses its official
  stable appcast at `https://release.files.ghostty.org/appcast.xml`.
- Entry identity is `macos-app:<lowercased bundle path>`.

## Linux inventory

- **XDG desktop entries** from `$XDG_DATA_HOME/applications` (default
  `~/.local/share/applications`), `$XDG_DATA_DIRS/applications` and the Flatpak and
  Snap export directories. Entries with the same id keep the first one in precedence
  order; `NoDisplay`, `Hidden`, non-application and stale entries are skipped.
- Flatpak applications are enriched from `flatpak list` and Snap packages from
  `snap list`; their entries use `flatpak:<id>` and `snap:<name>` identities.
- System packages (`apt`, `dnf`, `pacman`, `zypper`) are listed separately in the
  **System packages** category with installed and upgradable versions.
- Distribution packages are removed through the package manager that owns the desktop
  entry or executable. `cpc` never runs as root: privileged commands run one at a time
  with `sudo` (after a terminal `sudo -v` authorisation) or `pkexec`.

## Language ecosystems

On Windows, macOS and Linux the scanner also includes packages from language ecosystems; inside
WSL2 the same ecosystems are checked per distribution (see [WSL2 updates](wsl.md)).

- Global `npm` packages, including every nvm-managed Node version as a separate target.
- Node versions installed through `nvm` (Unix nvm and nvm-windows), compared with the
  newest LTS release.
- Crates installed with `cargo install`, discovered from `$CARGO_HOME/.crates2.json` or
  `.crates.toml`; registry installs are compared with crates.io, git sources are listed
  but not checked automatically.
- Python distributions from `pip` and isolated applications from `pipx` (compared with
  PyPI), plus Python packages inside WSL.
- Ruby gems from `gem` and Go tools installed with `go install` (compared with
  `proxy.golang.org`).

Inside WSL2 only global installations are checked: project checkouts, git repositories,
virtual environments and project-local `node_modules` are never inspected or updated.
Ecosystem packages are shown in **Up to date** when current and are never reported as
unmanaged; updates use the same skip/profile machinery as other providers.

## System updates

Operating-system updates are kept out of the application update list and shown in a
separate top-level **System** section in the TUI and desktop GUI. They cover Windows
Update (OS updates and drivers), macOS `softwareupdate`, Linux distribution packages,
firmware (`fwupd`) and Flatpak runtimes. System updates ignore profile skip rules,
cannot be uninstalled or skipped, and only require the normal confirmation before
installation. Installing them uses the platform's own verified mechanism (Windows
Update Agent, `softwareupdate`, distribution repositories); chipacabra never runs as
root and asks for elevation through the existing UAC, `osascript`, `sudo` or `pkexec`
helpers. Some updates need a restart, which the user performs manually.

## Providers

| Provider | Platform | How it checks | How it updates |
| --- | --- | --- | --- |
| `winget` | Windows | `winget upgrade --include-unknown --disable-interactivity`, parsed into rows and matched to the inventory; pinned ids and Roblox packages (versioned by their bootstrapper) are hidden; release dates come from parallel `winget show` calls. | `winget upgrade --id <id> --exact [--source <source>] --silent` with agreement and no-interactivity flags. |
| `roblox` | Windows | Finds Roblox Player and Studio by their `Roblox\Versions\version-*` install folders and reads the installed version from `Roblox*Beta.exe`; asks `clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer` or `WindowsStudio64` (`channel/LIVE`) for the current deployment and links the matching release notes page. | Downloads the versioned installer from `setup.rbxcdn.com`, verifies Authenticode and runs it with `version-<hash>`. |
| `scoop` | Windows | Discovers packages from `~/scoop/apps/*/current/manifest.json` and `$SCOOP_GLOBAL`; checks `scoop status` for outdated packages. Unavailable Scoop is treated as no packages. | `scoop update <name>` and `scoop uninstall <name>` through `cmd /C scoop`. |
| `chocolatey` | Windows | Discovers packages from the Chocolatey `lib` directory (`.nuspec`) and runs `choco outdated -r --no-progress`; pinned packages are skipped. | `choco upgrade`/`uninstall` run elevated through one UAC prompt. |
| `msstore` | Windows | `winget upgrade --source msstore --include-unknown --disable-interactivity`, keeping only `msstore` rows (no UI automation); explicit profile rules resolve the newest compatible package version from the public Microsoft Store display catalog, falling back to `winget show`. | `winget install --id <id> --exact --source msstore --silent ...` (Store updates an installed package in place). |
| `wsl` | Windows | Every WSL2 distribution: global OS packages (`apt`, `dnf`, `pacman`, `zypper`) and global language ecosystems (`npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem`, `go`); project-local packages are skipped. See [WSL2 updates](wsl.md). | Non-interactive upgrade inside the distribution: OS managers as root, ecosystems as the default user. |
| `npm` | All | `npm outdated -g --depth=0 --json` for the system npm and every nvm-managed Node version. | `npm install -g <package>@latest`; uninstalls with `npm uninstall -g`. |
| `nvm` | All | Compares installed nvm Node versions with the newest LTS from `nodejs.org/dist/index.json`. | `nvm install --reinstall-packages-from=<old> <new>` and updates the default alias when needed. |
| `cargo` | All | Reads Cargo metadata files and compares registry crates with crates.io. | `cargo install --force <crate>` (or `--git <url>`); uninstalls with `cargo uninstall`. |
| `pip` | All | `pip list --outdated --format=json` with interpreter fallbacks. | `pip install --upgrade <distribution>`; uninstalls with `pip uninstall -y`. |
| `pipx` | All | `pipx list --json` plus PyPI version lookups for each main package. | `pipx upgrade <environment>`; uninstalls with `pipx uninstall`. |
| `gem` | All | `gem outdated`; installed versions come from `gem list --local`. | `gem update --no-document <gem>`; uninstalls with `gem uninstall -aIx`. |
| `go` | All | `go version -m` for binaries in `GOBIN`/`GOPATH/bin`; latest versions come from `proxy.golang.org`. | `go install <module>@latest`; uninstall removes the installed binary. |
| `drivers` | Windows | Windows Update Agent COM API (`Microsoft.Update.Session`) searches visible `Type='Driver'` updates served through Microsoft Update; installed versions come from `Win32_PnPSignedDriver` by device name, and updates not newer than the installed version are skipped. Driver titles are parsed for offered versions; when a title has no version, the row shows `latest` with the driver release date. | Downloads and installs the selected update through Windows Update Agent in one elevated PowerShell helper (UAC); Windows enforces driver signature verification at install time. Uninstalling a driver row removes a bound third-party `oemNN.inf` package with `pnputil /delete-driver ... /uninstall /force`, or hides the Windows Update offer when no installed package exists. |
| `windows-update` | Windows | Windows Update Agent COM API searches visible `Type='Software'` updates (security, critical, cumulative and feature updates); preview/browse-only rows are skipped and the KB number is shown as the available version. | Downloads and installs the selected update through Windows Update Agent in one elevated PowerShell helper (UAC), accepting the update EULA when required. A restart may be needed after installation. |
| `macos-update` | macOS | `/usr/sbin/softwareupdate --list` in the C locale; entries are parsed into title, version, recommended and restart flags. | `softwareupdate --install <label>` through one `osascript` administrator prompt. The Mac is never restarted automatically. |
| `firmware` | Linux | `fwupdmgr get-updates --json`; devices with an available firmware release are matched with their installed version. | Refreshes metadata and runs `fwupdmgr update -y --no-reboot-check <device>` as root through `sudo` or `pkexec`. |
| `flatpak-runtime` | Linux | `flatpak list --runtime` and `flatpak remote-ls --runtime --updates`; runtimes are matched by full reference and shown in the System section. | `flatpak update --noninteractive -y <ref>`. |
| `brew` | macOS | `brew outdated --json=v2 --greedy`; pinned packages are skipped; casks match `.app` bundles by compact name, unmatched casks/formulae become synthesized entries. | `brew upgrade --cask <token>` or `brew upgrade <name>` with auto-update, hints and analytics disabled and `NONINTERACTIVE=1`. |
| `appstore` | macOS | Public iTunes Lookup API by bundle id, with ETag caching and the minimum macOS version respected. | `mas update <adam-id>` with an administrator prompt; when `mas` hangs after downloading, the downloaded package is kept, installed as root and the bundle version verified. |
| `macports` | macOS | Discovers installed ports with `port -q installed` and checks `port -q outdated` (`name installed < available`). Missing MacPorts yields no packages. | `port upgrade <name>` and `port uninstall <name>` as administrator through `osascript` (`with administrator privileges`), after validating the port name. |
| `sparkle` | macOS | Reads `SUFeedURL` and `SUPublicEDKey` from `Info.plist` (plus known delegate-supplied feeds such as Ghostty's), fetches the appcast (ETag cache, retries and stale-cache fallback) and picks the latest item compatible with this Mac's OS version, channel and hardware. | Downloads the enclosure, verifies its EdDSA signature and installs the archive. |
| `linux` | Linux | Detects `apt`, `dnf`, `pacman` and `zypper`; checks `apt-get --just-print upgrade`, `dnf check-update`, `pacman -Qu` or `zypper list-updates`. Installed packages are listed in the **System packages** category and upgrades appear in the **System** section. | Non-interactive upgrade through the distribution manager, one privileged command at a time. |
| `flatpak` | Linux | `flatpak list --app` and `flatpak remote-ls --app --updates`. | `flatpak update --noninteractive -y <id>`; uninstalls with `flatpak uninstall`. |
| `snap` | Linux | `snap list` and `snap refresh --list`. | `snap refresh <name>` as root; uninstalls with `snap remove`. |
| `github` | All | Profile rules map apps to repositories; asks the GitHub API for the latest release and compares versions. Rules with `distro` target ecosystem packages inside that WSL distribution. | Downloads the chosen asset, checks SHA-256, verifies the installer and runs it silently. For WSL rules a Linux asset is installed inside the distribution after the required checksum check. On Linux hosts the checksum-gated Linux asset installer runs instead: packages through the distribution manager and other formats per-user under `~/.local`. |

### GitHub Releases details

- Repository metadata, releases and repository searches are cached under
  `<cache>/chipacabra/github` with `ETag` revalidation. Sign in with `cpc auth
  login` or set `GITHUB_TOKEN`/`GH_TOKEN` to raise the rate limit.
- Release dates: `available_released` comes from `published_at`; the installed release
  date is looked up best-effort by trying `v<version>` and `<version>` tags.
- Release notes (`release_notes`) come from the release `body`; `release_url` is the
  release's `html_url`. Sparkle fills them from the appcast item's `<description>` and
  `<link>` or `<sparkle:fullReleaseNotesLink>`, App Store from `releaseNotes` and
  `trackViewUrl`.
- Asset selection keeps only installers for the current platform: `.exe`/`.msi` on
  Windows (MSI preferred), `.dmg`/`.pkg`/`.zip` on macOS in that preference order, Linux
  packages and archives on Linux. A
  profile `assets` entry for the current `os-arch` or `os` wins, then legacy `asset`;
  `learn --asset` and the GUI asset picker save into `assets` for the current platform.
- `silent_args` are split with Windows quoting rules.
- Downloaded installers are written to a unique temporary directory that is removed when
  the install finishes or fails.
- Rules with `distro = "<distribution>"` target an installed ecosystem package inside that
  WSL distribution. Without an explicit `asset`/`assets` pattern, Linux assets are chosen
  in `.deb`, `.rpm`, `.tar.gz`/`.tgz`/`.tar.xz`, `.zip`, `.AppImage`, `.sh` order with
  CPU-architecture preference. WSL installs require a `sha256` rule or GitHub asset digest
  and install as root inside the distribution (`.deb` via `apt-get`/`dpkg`, `.rpm` via
  `dnf`/`rpm`, archives extracted into `silent_args` or `/usr/local`, `.sh` run with
  `silent_args`, other files installed into `/usr/local/bin`). GitHub-installed WSL
  packages are not removed automatically.
- Linux hosts use the same Linux asset selection and mandatory SHA-256 check for host
  rules. `.deb`/`.rpm` packages install through the distribution manager with
  administrator rights; AppImages and bare binaries go to `~/.local/bin`, archives to
  `~/.local/opt/<name>` (or `silent_args`), and `.sh` installers run as the user.
  Privileged commands use `sudo` (after a terminal prompt) or `pkexec`; in a desktop GUI
  without a terminal `pkexec` is used.

## Merging results

- Self-updating and OS/vendor-managed Windows components (Steam content, Office
  Click-to-Run, Visual Studio Installer/SDK components, Windows Update components,
  NVIDIA/Intel/Realtek drivers and HP printer software) are classified as managed
  (`steam`, `office`, `visual-studio`, `windows-update`, `nvidia`, `intel`,
  `realtek`, `hp`) and shown under **Up to date** instead of **No source**.
- Vendor-only applications without an automated source (CryptoPro, Rostelecom)
  remain in **No source** with a specific explanation.
- Sorting is deterministic: provider priority (`roblox`/`brew`/`winget`, then
  `scoop`/`chocolatey`/`macports`/`msstore`/`appstore`/`linux`/`flatpak`/`snap`, then
  `sparkle`, `github`, `wsl`,
  `drivers`, then the language ecosystems `npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem` and
  `go`), then normalized app name, package id, provider and entry id.
- WSL checks and driver searches continue on partial errors; a failing leftover scan is
  reported like any other provider error while its updates are kept.
- One update is kept per installed application; the higher-priority provider wins.
- A provider check returns both updates and partial errors. A failed GitHub rule or a
  failed WSL distribution is recorded while the rest of the check continues.
- Updates reported for orphaned inventory entries are dropped.

## Verification

Every downloaded installer is checked before execution; see
[Security and trust](security.md) for the policy.

- **SHA-256** — the rule's `sha256` or the asset digest published by GitHub; a `sha256:`
  prefix is accepted.
- **Windows** — Authenticode via `WinVerifyTrust` with cached trust state and no UI.
- **macOS `.pkg`** — `pkgutil --check-signature` and `spctl --assess --type install`.
- **macOS bundles and executables** — `codesign --verify --deep --strict` and
  `spctl --assess --type execute`; both are required because `codesign` alone accepts
  ad-hoc and self-signed signatures.
- **Sparkle** — the archive's EdDSA signature against the app's `SUPublicEDKey`.
- **Linux GitHub assets** — a matching SHA-256 from the rule or GitHub asset digest is
  mandatory on Linux hosts and inside WSL; generic Linux distributions have no platform
  signature check, so the checksum is the trust anchor. Distribution packages rely on
  repository signatures.
- Direct installer execution is refused on platforms without signature verification.
