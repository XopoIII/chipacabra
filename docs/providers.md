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
- Entry identity is `macos-app:<lowercased bundle path>`.

## Providers

| Provider | Platform | How it checks | How it updates |
| --- | --- | --- | --- |
| `winget` | Windows | `winget upgrade --include-unknown --disable-interactivity`, parsed into rows and matched to the inventory; pinned ids are hidden; release dates come from parallel `winget show` calls. | `winget upgrade --id <id> --exact [--source <source>] --silent` with agreement and no-interactivity flags. |
| `scoop` | Windows | Discovers packages from `~/scoop/apps/*/current/manifest.json` and `$SCOOP_GLOBAL`; checks `scoop status` for outdated packages. Unavailable Scoop is treated as no packages. | `scoop update <name>` and `scoop uninstall <name>` through `cmd /C scoop`. |
| `chocolatey` | Windows | Discovers packages from the Chocolatey `lib` directory (`.nuspec`) and runs `choco outdated -r --no-progress`; pinned packages are skipped. | `choco upgrade`/`uninstall` run elevated through one UAC prompt. |
| `msstore` | Windows | `winget upgrade --source msstore --include-unknown --disable-interactivity`, keeping only `msstore` rows (no UI automation). | `winget upgrade --id <id> --exact --source msstore --silent ...`. |
| `wsl` | Windows | Every WSL2 distribution, every detected package manager. See [WSL2 updates](wsl.md). | Non-interactive root upgrade inside the distribution. |
| `drivers` | Windows | Windows Update Agent COM API (`Microsoft.Update.Session`) searches visible `Type='Driver'` updates served through Microsoft Update; installed versions come from `Win32_PnPSignedDriver` by device name, and updates not newer than the installed version are skipped. Driver titles are parsed for offered versions; when a title has no version, the row shows `latest` with the driver release date. | Downloads and installs the selected update through Windows Update Agent in one elevated PowerShell helper (UAC); Windows enforces driver signature verification at install time. Uninstalling a driver row removes a bound third-party `oemNN.inf` package with `pnputil /delete-driver ... /uninstall /force`, or hides the Windows Update offer when no installed package exists. |
| `brew` | macOS | `brew outdated --json=v2 --greedy`; pinned packages are skipped; casks match `.app` bundles by compact name, unmatched casks/formulae become synthesized entries. | `brew upgrade --cask <token>` or `brew upgrade <name>` with auto-update, hints and analytics disabled and `NONINTERACTIVE=1`. |
| `appstore` | macOS | Public iTunes Lookup API by bundle id, with ETag caching and the minimum macOS version respected. | `mas update <adam-id>` with an administrator prompt; when `mas` hangs after downloading, the downloaded package is kept, installed as root and the bundle version verified. |
| `macports` | macOS | Discovers installed ports with `port -q installed` and checks `port -q outdated` (`name installed < available`). Missing MacPorts yields no packages. | `port upgrade <name>` and `port uninstall <name>` as administrator through `osascript` (`with administrator privileges`), after validating the port name. |
| `sparkle` | macOS | Reads `SUFeedURL` and `SUPublicEDKey` from `Info.plist`, fetches the appcast (ETag cache, retries and stale-cache fallback) and picks the latest item compatible with this Mac's OS version, channel and hardware. | Downloads the enclosure, verifies its EdDSA signature and installs the archive. |
| `github` | Both | Profile rules map apps to repositories; asks the GitHub API for the latest release and compares versions. | Downloads the chosen asset, checks SHA-256, verifies the installer and runs it silently. |

### GitHub Releases details

- Repository metadata, releases and repository searches are cached under
  `<cache>/chipacabra/github` with `ETag` revalidation. Sign in with `cpc auth
  login` or set `GITHUB_TOKEN`/`GH_TOKEN` to raise the rate limit.
- Release dates: `available_released` comes from `published_at`; the installed release
  date is looked up best-effort by trying `v<version>` and `<version>` tags.
- Release notes (`release_notes`) come from the release `body`; `release_url` is the
  release's `html_url`. Sparkle fills them from the appcast item's `<description>` and
  `<link>`, App Store from `releaseNotes` and `trackViewUrl`.
- Asset selection keeps only installers for the current platform: `.exe`/`.msi` on
  Windows (MSI preferred), `.dmg`/`.pkg`/`.zip` on macOS in that preference order. A
  profile `assets` entry for the current `os-arch` or `os` wins, then legacy `asset`;
  `learn --asset` and the GUI asset picker save into `assets` for the current platform.
- `silent_args` are split with Windows quoting rules.
- Downloaded installers are written to a unique temporary directory that is removed when
  the install finishes or fails.

## Merging results

- Sorting is deterministic: provider priority (`brew`/`winget`, then
  `scoop`/`chocolatey`/`macports`/`msstore`/`appstore`, then `sparkle`, `github`, `wsl`,
  `drivers`), then normalized app name, package id, provider and entry id.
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
- On platforms without verification, downloads are refused rather than run unchecked.
