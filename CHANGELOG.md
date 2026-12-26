# Changelog

English · [Russian](CHANGELOG.ru.md) · [Chinese](CHANGELOG.zh.md)

All notable changes to chipacabra, from the first public release. Releases are tagged in
git; the latest published release notes are also in [English](RELEASE_NOTES.md),
[Russian](RELEASE_NOTES.ru.md) and [Chinese](RELEASE_NOTES.zh.md).

## v0.22.0 - 2026-12-26

### Features
- Replaced the generic cube app icon and `cp` badges with a new pixel-art Chupacabra mascot rendered from one canonical `13x12` grid (`chipacabra_core::brand`) using platform HIG proportions (Apple `824/1024` squircle & `~15pt` menu bar glyph on macOS, `896/1024` on Windows/Linux) across macOS, Windows, Linux, GUI, TUI, CLI and the documentation site.
- Added selectable **Icon color** (`Auto` adaptive monochrome, `Mint`, `Coral`, `Blue`) in both desktop GUI and TUI Settings, persisted in `gui-settings.json` and updating the GUI sidebar, macOS Dock and menu bar template, Windows/Linux tray and window icon, TUI Navigation Rail and CLI banners live.
- Added Unicode half-block pixel-art Chupacabra headers in `cpc tui`, `cpc` and `cpc doctor`, respecting the saved icon color, terminal theme and `NO_COLOR`.
- Detected already-installed/staged system updates waiting for a reboot across macOS (`SystemVersion.plist` on the staged Update volume), Windows (`IUpdate.RebootRequired`) and Linux firmware (`fwupd` `needs-reboot` / `needs-activation`): GUI, TUI and CLI now badge them as **Restart pending**, explain the status in the Inspector, and block accidental re-installation.

## v0.21.0 - 2026-12-26

### Features
- Unlocked read-only navigation, selection and Inspector while update, uninstall or cleanup operations run.
- Added backend operation claims for updates, uninstalls, leftover cleanup and maintenance: unrelated apps and leftovers can be removed while an update batch runs, while queued updates, overlapping paths and shared package managers stay protected.
- Added per-operation cancellation (`cancel_operation`), active operation snapshots (`active_operations`) and scoped journals/logs for concurrent operations.

## v0.20.1 - 2026-12-26

### Bug fixes
- Fixed macOS system update checks to show the installed macOS and Safari versions and accept `softwareupdate` labels containing non-breaking spaces.
- Fixed gem version verification misreading Ruby default gems such as `bundler (default: 4.1.4, 4.1.3)` as outdated.
- Included Homebrew `stdout` diagnostics in failed upgrade errors so link conflicts list the conflicting file.

## v0.20.0 - 2026-12-26

### Features
- Added a separate top-level **System** section in the TUI and desktop GUI for OS updates:
  `windows-update` (non-driver Windows Update software updates), `macos-update`
  (`softwareupdate`), Linux `firmware` (`fwupdmgr`), `flatpak-runtime` and the existing
  Linux system packages and Windows Update drivers. System updates cannot be skipped or
  uninstalled and ignore profile skip rules.
- Added automatic startup update checks and an interactive self-update flow: the TUI has a
  self-update modal (`U` or Settings), a progress bar and a startup banner/rail action; the
  desktop GUI shows an update banner with download progress, updates the installed `cpc` CLI
  from Settings, and supports self-update on Linux through the signed release manifest.
- Extended the signed CLI manifest with the Linux `cpc` asset and desktop `guiAssets`.
- Updated Rust dependencies in both workspaces and npm packages in the desktop GUI.

## v0.19.1 - 2026-12-24

### Bug fixes
- Fixed Linux clippy and tests in leftover code (`leftovers/assess.rs`, `leftovers/orphans.rs`).
- Updated the Windows self-update archive test to use the expected binary name (`self_update/archive.rs`).
- Switched the macOS arm64 CI runner to `macos-15`.
- Updated GUI development tooling to override the vulnerable `parse5` dependency.
- No user-facing behavior changed; the release was rebuilt from a green `main`.

## v0.19.0 - 2026-12-24

### Features
- Added `cpc self-update` with a Minisign-signed release manifest (`chipacabra-release.json`), SHA-256/size verification, archive extraction and an atomic binary replacement; development builds are refused.
- Added desktop self-update checks and installation through the signed Tauri updater endpoint in Settings.
- Added publisher identity pinning (macOS Team ID, Windows certificate subject) with a local trust ledger; changed publishers and weaker evidence require explicit manual flags.
- Added optional `[policy]` settings: release cooldown, manual major upgrades, OSV advisory lookup, plus Sparkle critical/phased/minimum-auto hints.
- Added `learn` hints from bundled `app-update.yml` (`provider: github`, validated owner/repo).
- Enriched ecosystem updates with OSV advisory comparisons when opted in; `cpc show` and JSON expose fixes/remaining/introduced advisories.
- Parallelized independent GitHub rule and Sparkle feed lookups with deterministic output order.

### Bug fixes and cleanup safety
- Failed quarantines and registry export failures keep leftovers in place instead of deleting them permanently.
- Orphan application-data folders with documents, databases or nested executables are marked `risky`, symlinks are ignored, and risk is reassessed at clean time.
- Pinned all GitHub Actions to commit SHAs, verified their checksums in a check script, and replaced the mutable actionlint download with pinned extraction.

## v0.18.0 - 2026-12-23

### Linux support

- Added a Linux host backend: XDG desktop-entry scanner, Flatpak and Snap inventory,
  and a `linux` provider for `apt`, `dnf`, `pacman` and `zypper` packages with a
  separate **System packages** category.
- Enabled language ecosystems and GitHub Releases on Linux hosts: Linux assets are
  selected automatically, a SHA-256 checksum is mandatory, `.deb`/`.rpm` packages
  install through the distribution manager, while AppImages, archives, `.sh`
  installers and binaries go to `~/.local`.
- Added Flatpak and Snap providers and Linux uninstall planning through the owning
  package manager, Flatpak/Snap commands, or user-local desktop-entry cleanup.
- Added Linux leftovers, maintenance cache actions, `cpc doctor` checks, and a
  systemd user timer for `cpc schedule`.
- chipacabra never runs as root on Linux: privileged commands are elevated one at a
  time through `sudo` (after an interactive `sudo -v` prompt) or `pkexec`.
- Added the interactive TUI **System** tab and Linux desktop GUI support through
  `pkexec`; CI builds the GUI on Linux and releases publish Linux x64 CLI and GUI
  archives plus a `.deb`; `install.sh` now installs on Linux.

## v0.17.3 - 2026-12-23

- The GUI can now resolve profile sync conflicts rule by rule, and WSL update actions
  are right-aligned.
### Bug fixes and cleanup safety

- Application and update search now matches only the application name and package ID in
  both the desktop GUI and the TUI; provider, source, version, publisher and other
  metadata no longer match the text query. Provider filtering stays on the dedicated
  provider filter.
- Cleanup actions release their buttons immediately after the operation finishes; the
  plan refreshes in the background only for the affected provider, and post-action update
  checks no longer lock the interface.
- Maintenance actions can expand their full path details with an individual size for every
  path. Path-based actions offer a separate confirmed clean button per path, and the
  backend verifies that the selected path belongs to the action.
- macOS system diagnostic logs now use `/usr/bin/log erase --all` with administrator
  rights instead of `rm -rf`, the protected CoreSimulator dyld cache action was removed,
  and administrator command errors strip the `osascript` wrapper.

## v0.17.2 - 2026-12-23

### Documentation and TUI

- Replaced outdated screenshots with localized high-DPI captures for English,
  Russian and Simplified Chinese (`docs/screenshots/{en,ru,zh}/`) covering the desktop
  GUI (Updates in One Dark and One Light, WSL2, Cleanup, Apps) and the interactive
  `cpc tui` (Updates in One Dark and One Light, Cleanup, Apps).
- Added a reproducible screenshot pipeline (`scripts/gen-screenshots.mjs`) that renders
  the real SolidJS GUI and real `ratatui` frames with native `.app` icons.
- Rewrote the README screenshot showcase in all three languages with theme-aware GUI and
  TUI heroes plus a collapsible gallery.
- Widened the TUI Navigation Rail from 22 to 24 columns so cleanup size badges
  (`610.0 MiB`) are not truncated in wide layouts.

## v0.17.1 - 2026-12-23

### TUI

- Fixed the `u` / `x` split: `u` only updates, cleans or runs maintenance and never
  uninstalls; `x` uninstalls selected (or highlighted) applications in Updates and Apps
  and is now exposed in the Updates action bar. Uninstall progress has a dedicated
  progress card and failed removals are shown in the log and alert banner.
- Mouse input is more reliable: capture errors are surfaced, pending terminal events are
  drained each tick, Doctor/Settings are clickable in the narrow header, hitboxes respect
  wide Unicode characters, modal lists scroll with the wheel, and clicking outside a
  non-destructive modal closes it. Modal content scrolling was fixed for short terminals.
- `n` opens details in Apps, Cleanup and Activity; Apps action hints match the current
  row type. Help is localized in English, Russian and Chinese, and Windows system locale
  detection now uses the OS locale.
- Fixed filtering and selection: `a` selects WSL updates, hidden selections are dropped
  consistently, filters cover displayed fields (installed version, publisher, path,
  localized labels, leftover risk/size), app kind labels are localized, stale or
  incompatible provider filters are reset, and counts stay consistent.
- Updated CLI/TUI documentation in English, Russian and Chinese.

## v0.17.0 - 2026-12-23

### TUI

- Redesigned `cpc tui` with an adaptive 3-zone component layout matching the desktop
  GUI: left Navigation Rail with live counts and Doctor health, central Toolbar with
  search/provider/grouping controls, workspace lists with Action Bar, and a live right
  Inspector panel (toggle with `I`, scroll with `J`/`K` or mouse wheel). Layout adapts
  from wide terminals down to 80x24.
- Theme system: `Terminal (ANSI)` default plus `One Dark` and `One Light` truecolor
  themes; interface localization (`System`, `English`, `Russian`, `Simplified Chinese`);
  mouse click and wheel support enabled by default and toggleable in Settings. Theme,
  language and mouse preferences persist in `gui-settings.json`.
- Updates and Apps parity: provider filter (`p`), Flat / By-provider grouping (`g`) with
  collapsible groups, collapsible WSL2 and Skipped sections with background WSL2 scan on
  Windows, Apps segmented sub-tabs (`All`, `Up to date`, `WSL2`, `No source`).
- Interactive Uninstall Preview modal (single and batch, with selectable leftovers on
  macOS), non-blocking Find Source with GitHub release preview and asset picker,
  contextual alert banners for blockers, failed updates, provider errors, sync errors and
  interrupted batches.
- Unified Cleanup section (Leftovers sorted by kind and size with reclaimable total plus
  async Source cleanup), Quarantine / Undo picker (`z`), session log overlay (`L`),
  Doctor modal (`d`) with auto-fix report, OSC 52 CLI copy (`y`), release URL (`o`) and
  reveal path (`e`).
- Settings modal (`s`): theme, language, mouse, GitHub Device Flow / PAT auth and API
  quota, GitHub Gist profile sync (enable, link, sync now, disconnect, delete) and daily
  scheduler controls.
- Added tests for TUI state, i18n, formatting and wide/narrow render layouts; updated
  CLI/TUI documentation in English, Russian and Chinese.

## v0.16.2 - 2026-12-22

### Shared application layer

- Added `chipacabra-app`, a shared use-case layer for the CLI, TUI and GUI: checks,
  install batches, skip/learn, cleanup, maintenance, uninstall planning and execution,
  diagnostics, GitHub auth, Gist sync and scheduling. Progress and per-item results use
  typed `AppEvent`s; cancellation uses scoped `CancelToken`s while keeping the legacy
  process-wide flag as a fallback.
- GUI cleanup, maintenance, doctor fixes, GitHub auth, Gist sync, source search and
  single uninstall now delegate to shared services; platform helpers such as the tray,
  Touch ID, elevation and App Store batching stay in the GUI adapter.

### CLI

- New commands: `cpc clean` (alias `cleanup`), `cpc maintenance`, `cpc uninstall`,
  `cpc quarantine` and `cpc doctor --fix`; `cpc apps` is an alias for `cpc scan`.
  Destructive commands show a plan first, support `--dry-run`, `--yes` and `--json`,
  require `--yes` without a TTY, and write data to stdout and progress/errors to stderr.
- `cpc check`, `show`, `skip`, `unskip`, `upgrade`, `auto`, leftovers, undo, doctor,
  history, schedule, sync and auth run through the shared application services.

### TUI

- `cpc tui` now has six sections (Updates, Apps, Cleanup, Maintenance, Activity, Doctor)
  with number/Tab navigation, confirmation modals, cancellation of running operations,
  detail overlays and section-specific help.
- Updates show install stages, skipped rows and skip/unskip, blocker retry and provider
  errors. Apps show up-to-date, WSL and unmanaged applications with uninstall and a source
  picker (GitHub, package managers, optional asset). Cleanup cleans leftovers with
  risk/size/reason and undoes quarantine; Maintenance runs source cleanup; Activity and
  Doctor show history, checks and safe fixes.
- Added headless rendering, state, cancellation and source-picker tests.

### Tests and documentation

- Added `chipacabra-app` unit tests, CLI integration tests and TUI tests; updated CLI,
  TUI and development documentation in English, Russian and Chinese.

## v0.16.1 - 2026-12-22

### Releases and installation

- GitHub Releases now include the desktop GUI: `chipacabra.app` tarballs for macOS Apple
  Silicon and Intel (ad-hoc signed) and a per-user NSIS installer for Windows x64. The
  release workflow validates every project version against the tag, checks the macOS
  bundle metadata, ad-hoc signs the macOS app, and generates `SHA256SUMS` and provenance
  attestations for both CLI and GUI assets.
- `install.sh` and `install.ps1` now install the desktop app together with `cpc`, verify
  both archives against `SHA256SUMS` before changing the system, and ask what to launch
  afterwards: the desktop app, `cpc tui`, or nothing. `CHIPACABRA_LAUNCH=gui|tui|none` or
  `CHIPACABRA_NO_LAUNCH=1` controls the prompt, and `CHIPACABRA_APP_DIR` changes the
  macOS app destination.
- README, FAQ, GUI and development guides in English, Russian and Chinese describe the
  desktop downloads, installation locations and unsigned-binary warnings.

## v0.16.0 - 2026-12-22

### Releases and installation

- GitHub Releases now publish prebuilt `cpc` archives for Windows x64, macOS Apple Silicon
  and macOS Intel via `.github/workflows/release.yml`, with `SHA256SUMS` and GitHub build
  provenance attestations. The workflow validates the tag against the workspace version
  and smoke-tests the native binaries.
- One-command installers `install.sh` (macOS) and `install.ps1` (Windows) download the
  latest release, verify the archive against `SHA256SUMS`, install `cpc` into a per-user
  directory and print next steps. `CHIPACABRA_VERSION` pins a release and
  `CHIPACABRA_INSTALL_DIR` changes the destination.
- The README, FAQ and development guide document downloads, checksum and attestation
  verification, and the release process in English, Russian and Chinese.

## v0.15.0 - 2026-12-22

### Providers and Windows inventory

- Explicit `msstore` profile rules now resolve the newest compatible package version
  from the public Microsoft Store display catalog, with ETag caching and fallback to
  `winget show`. Updates are installed through `winget install --source msstore`
  because `winget upgrade` does not see Store catalog versions.
- Self-updating and OS/vendor-managed Windows components (Steam content, Office
  Click-to-Run, Visual Studio Installer/SDK components, Windows Update components,
  NVIDIA/Intel/Realtek drivers and HP printer software) are classified as managed
  (`steam`, `office`, `visual-studio`, `windows-update`, `nvidia`, `intel`, `realtek`,
  `hp`) and shown under **Up to date** instead of **No source**.
- Vendor-only applications without an automated source (CryptoPro, Rostelecom/Gosuslugi
  plugin) remain under **No source** with specific explanations.

## v0.14.0 - 2026-12-22

### Desktop GUI

- Cleanup now covers Windows storage: browser profile caches (Chrome, Edge, Brave,
  Chromium, Yandex and Firefox), Zed, VS Code and TabNine caches, crash dumps and VS Code
  logs, the Windows npm cache in `%LOCALAPPDATA%\npm-cache`, the GUI webview cache, and
  system Windows Update, Delivery Optimization and error-report caches with one
  administrator prompt.
- WSL2 cleanup adds nvm download cache, uv cache, pnpm store and goimports cache actions.
- The Apps tab now has a segmented **All / Up to date / WSL2 / No source** filter;
  **WSL2** and **No source** are collapsible accordions docked above the action bar with
  always-visible headers and full-width rows matching host applications. The toolbar
  provider filter also lists **WSL2** and **No source**.
- Inline cleanup confirmations place the cancel cross in a reserved slot to the left of
  the confirm button so the button keeps its position and size.

### Providers and reliability

- nvm updates (host and WSL2) now remove the superseded Node version after installing
  the new one and migrating global packages, fixing repeated Node.js update offers.
- WSL2 nvm uninstall now switches away from the currently-active Node version (or
  deactivates nvm when it is the only version) and updates the default alias before
  removing it.
- WSL2 pip updates retry with `--ignore-installed` when a Debian-managed dependency
  blocks the upgrade with `RECORD file not found`.
- Go tools (host and WSL2) install using the package path recorded by `go version -m`,
  fixing `go install` failures for nested commands such as `staticcheck`.
- WSL2 npm uninstall previews and logs name the nvm Node version they target.

## v0.13.0 - 2026-12-22

### Desktop GUI

- Added a **WSL2** section to the Apps tab with installed packages from APT, DNF,
  Pacman, Zypper and global npm, nvm, Cargo, pip, pipx, gem and Go environments grouped
  by distribution, showing manager, installed and offered versions, and supporting batch
  uninstall through the existing preview.
- WSL2 updates now stream download and installation stages to the footer with downloaded
  bytes, total size when reported and transfer speed sampled from distribution caches.
- Added WSL2 cleanup actions to the Cleanup tab: APT/DNF/Pacman/Zypper caches and
  autoremove, npm cache/npx/logs, pip cache, Cargo registry/git caches, gem cleanup/cache
  and Go caches.
- Batch uninstall lists no longer collapse into empty bars when many applications are
  selected; modal cards keep their height and scroll.
- WSL2 distribution headers and actions wrap cleanly instead of overflowing.
- User-scope and per-user tool updates now run outside the elevated Windows helper while
  machine-wide winget and GitHub installs keep using one UAC prompt.

### Providers and reliability

- WSL2 pip checks skip Debian/Ubuntu-managed distributions under `/usr/lib`, avoiding
  `RECORD file not found` failures; WSL2 npm updates install the offered compatible
  version instead of `@latest`, fixing `EBADENGINE` on older Node versions.
- Host npm updates also pin the offered version; pip checks prefer `python -m pip` and
  fall back to the next candidate when a launcher refuses to run.
- Console output decoding now recognizes UTF-16LE and UTF-16BE with or without a BOM,
  fixing garbled `wsl.exe --status` output in diagnostics.
- winget reports an explicit administrator-context error for user-scope packages,
  retries packages with no offered upgrade when multiple versions are installed, and
  removes all installed versions before installing fresh.
- Windows registry scanning resolves Qt maintenance-tool icon paths to the real product
  executable and chooses the newer version when the executable reports one.
- Roblox keeps the newest installed entry when stale duplicates exist.

## v0.12.0 - 2026-12-22

### Desktop GUI

- Source cleanup now covers storage outside package managers: Cargo `target/` build
  directories discovered through `CACHEDIR.TAG` under `~/Programming`, `~/Projects`,
  `~/Developer`, `~/src` and `~/code` (override with `CHIPACABRA_PROJECT_ROOTS`),
  Chrome/Brave/Edge caches and browser updater downloads, Zed and TabNine caches,
  temporary files and user logs older than 7 days, and the chipacabra webview cache.
  macOS also offers the CoreSimulator dyld cache and system diagnostic logs with one
  administrator prompt.
- Cleanup previews for age-filtered actions count only files that will actually be
  removed. The Cleanup tab keeps source cleanup available without active update
  providers and labels leftover volume as cleanable instead of free.
- The Cargo registry cache action also clears the sparse registry index.
- Quarantine is pruned automatically at CLI and GUI startup (7 days / 512 MB), and
  leftover cleanup notes explain that files stay in quarantine until pruning or
  `cpc undo`.
- macOS orphan-data detection no longer treats helper or companion bundles of installed
  applications (Telegram, Bitwarden, Keka and similar) or chipacabra's own data as
  leftovers.

### CLI

- Added `cpc storage [--path <dir>] [--limit N] [--files <MB>] [--json]` to show the
  largest directories and, optionally, files under a path.

### Documentation

- Documented storage cleanup, quarantine pruning and `cpc storage` in English, Russian
  and Chinese.

## v0.11.0 - 2026-12-22

### Desktop GUI

- Added source cleanup in the Cleanup tab for every active source: Homebrew old versions,
  unused dependencies and cache; npm cache, old npx packages and logs; pip cache; Cargo
  registry and git caches; gem cleanup, RubyGems cache and broken gem installs; App Store
  cache/downloads; GitHub release cache; and old chipacabra operation logs. Actions show a
  preview, size, confirmation and result.
- Cleanup now reports live progress in the footer (current item or command line, counters
  and an indeterminate bar when the total is unknown) and can be stopped. Deleting all
  leftovers is a cancellable backend batch with progress and partial results.
- Long operation output is summarized from the tail; partial Homebrew cleanup warnings are
  shown concisely instead of dumping the whole `Removing:` log.
- Leftovers appear above source cleanup, with Delete all actions for the whole list and per
  group, plus loading placeholders while cleanup options load.
- The footer progress bar moves below the status text on narrow windows instead of
  overlapping download speed.
- Touch ID setup explains when macOS requires Full Disk Access and offers a button to open
  the privacy settings pane; wrapped `osascript` errors are cleaned up.
- App Store single updates and Homebrew upgrades now forward provider progress, including
  cache-sampled Homebrew download speed.

### Providers and reliability

- Version ordering handles mixed alphanumeric pre-releases (`10.1beta04` > `10.0.3`), so
  beta applications are no longer offered a downgrade to an older stable release.
- Sparkle selects appcast items by machine build version (`sparkle:version`) and checks the
  installed bundle build, fixing false updates from malformed `shortVersionString` values
  such as Ghostty's old commit-hash entry.
- Cargo updates preserve the features used for the original install (`--features cli`),
  wait up to 60 minutes for heavy builds and verify the installed version afterwards.
- `gem` prefers a Homebrew Ruby when available, falls back to `--user-install` for
  root-owned gem directories or an administrator prompt on macOS, detects `RubyGems` errors
  reported with exit status 0, verifies the installed version and strips broken-extension
  warnings.
- pip self-updates fall back to `--ignore-installed` for Homebrew-managed pip, remove stale
  distribution metadata and verify the resulting version.

## v0.10.0 - 2026-12-21

### Desktop GUI

- Added live install progress: downloads show transferred bytes, total size and speed,
  winget phases (preparing, downloading, verifying, installing), retry notices and an
  elapsed installation timer in the footer.
- Successful items leave the update list as soon as their result arrives; failures stay
  listed with a compact first-line error and full details in Activity and the log tooltip.
- Added a Stop button that appears when hovering the disabled Update button. It cancels
  the current process tree and stops the remaining items; completed updates stay applied.
- Added batch uninstall from the Updates tab, Apps tab and WSL2 distributions with one
  preview, progress, per-item results and isolated retry of failures. Host uninstalls share
  one UAC prompt.
- The elevated install helper now owns the operation log, history entries, active-operation
  journal and a heartbeat. Closing the GUI keeps the batch running, and restarting
  reattaches to live progress or records an interruption marker.
- Added a copy button for the GitHub device code and a list of profile Gists on GitHub so
  another machine's Gist can be selected and linked.
- Activity keeps up to 200 entries; history details include updated versions and durations.

### Providers and reliability

- Winget transient network failures retry up to three times with classified error
  messages. Different installer technologies (PowerShell MSI to MSIX) now uninstall the
  old package first, stale packages attempt a direct install, and running app blockers
  are closed before one retry.
- pip self-upgrades retry through `python -m pip` when pip refuses to modify itself; pip
  updates and uninstalls pass `--break-system-packages` with an old-pip fallback.
- Streaming downloads with progress reporting for GitHub Releases, Roblox, Sparkle, macOS
  installers and WSL. Windows console output decodes UTF-8 first and falls back to CP866.
- WSL npm previews no longer append Node version text into the shell command.

## v0.9.2 - 2026-12-21

### Desktop GUI

- Added English, Russian and Simplified Chinese localization for the GUI. The default
  follows the OS locale (English fallback), and Settings offers System / English / Russian
  / Simplified Chinese with immediate, persisted switching. Backend progress, diagnostics,
  history, cleanup and provider errors are keyed messages; raw tool/OS output stays
  verbatim.
- Added macOS Touch ID for administrator prompts. Settings can enable `pam_tid.so` in
  `/etc/pam.d/sudo_local`; privileged operations then authenticate via `sudo` with Touch ID
  and fall back to the password prompt.
- Selected Mac App Store updates now run as one privileged batch with a single
  password/Touch ID prompt while keeping per-app progress, results and history.
- Failed updates stay listed with a summary banner showing each error and actions to retry
  failed items or open Activity; provider error banners gained **Check again**.
- The Inspector starts on the overview and no longer auto-selects the first row when
  switching tabs.
- Orphaned root-owned launchd autostart entries request administrator rights during cleanup,
  and false blocker prompts for download failures or app extensions are suppressed.

### Providers and reliability

- Mac App Store package capture now links the newest `.pkg` as soon as the download starts,
  tracks its inode/size/mtime, validates the archive, polls briefly for the short-lived
  receipt and falls back to the installed MAS receipt if needed.
- Sparkle downloads are no longer limited to 10 MiB; archives up to 512 MiB are accepted
  using the appcast length, fixing Keka and similar large updates.
- Documented the localization, Touch ID and App Store behavior in `docs/gui.md` and
  `docs/development.md` (with Russian and Chinese mirrors).

## v0.9.1 - 2026-12-21

### Documentation and GUI polish

- Replaced outdated screenshots with high-DPI captures of the redesigned three-pane GUI
  (`overview-dark`, `overview-light`, `wsl2`, `cleanup`, `apps`).
- Compacted `README.md`, `README.ru.md` and `README.zh.md` with theme-aware hero preview,
  collapsible gallery and a concise documentation table pointing details to `docs/` and
  the Starlight site.
- Updated `scripts/build-docs-site.mjs` to rewrite HTML `<img src>` / `<source srcset>`
  and nested badge links cleanly during documentation site builds.
- Updated the sidebar version badge in the GUI to match the current release.

## v0.9.0 - 2026-12-21

### Desktop GUI redesign

- Rebuilt the desktop window around a three-pane layout: a navigation rail with live
  section counters, WSL2 status, Undo cleanup, Doctor and Settings; a central workspace
  with a unified toolbar (live search, provider filter, flat/provider grouping, refresh)
  and action bar; and a right Inspector that becomes a slide-over drawer below 840 px.
  The default window is 960×660 (minimum 600×520) with System / Dark / Light themes.
- Split the SolidJS frontend into modules (`Sidebar`, `Toolbar`, `UpdatesView`,
  `AppsView`, `CleanupView`, `ActivityView`, `Inspector`, `Dialogs`). The Inspector shows
  publisher, provider/package ID with copy, discovery source, bundle ID, install path
  with Reveal in file manager, raw versions, a copyable `cpc` command and release notes
  with an Open release page link.
- Combined **Up to date** and **No update source** into the **Apps** tab with segmented
  filters; uninstall previews now work for up-to-date and skipped applications as well
  as pending updates. Added Settings for Appearance/GitHub/Gist sync, Environment
  diagnostics with **Fix all**, keyboard shortcuts (`/`/`⌘K`, `1`–`4`, `⌘R`, `Esc`), and
  safer `open_url`/`reveal_path` commands.
- Grouped **Cleanup** leftovers with reclaimable size, risk labels and inline delete;
  fixed clipping so long leftover lists scroll instead of collapsing.
- Expanded WSL2 background result merging to skipped, up-to-date, leftover and unmanaged
  entries and surfaced progress failures in the detailed dialog.

### Providers and sources

- Added a **Roblox** provider for Windows Player and Studio: it reads the installed
  product version from `Roblox*Beta.exe`, queries the Roblox LIVE client-version API,
  offers the matching versioned installer from `setup.rbxcdn.com` and verifies
  Authenticode before running it. `winget` now skips Roblox bootstrapper packages, and
  registry scanning reads the real product binary metadata.
- Added automatic Sparkle detection for Ghostty on macOS: when
  `com.mitchellh.ghostty` has `SUPublicEDKey` but no `SUFeedURL`, the scanner uses the
  official stable appcast `https://release.files.ghostty.org/appcast.xml`. Appcast
  parsing now also understands `sparkle:fullReleaseNotesLink`.
- GitHub repository previews now treat a missing `/releases/latest` (HTTP 404) as a
  repository without published releases and show an actionable warning instead of a
  provider HTTP 404 error.

### Fixes and maintenance

- Fixed operations checks building on macOS and updated provider coverage and tests.
- Updated documentation, README files and `llms.txt` in English, Russian and Chinese.

## v0.8.1 - 2026-12-21

### WSL2 and GUI

- WSL2 checks now run in the background after the host list loads, so the window is
  immediately usable and does not wait for WSL2 packages. Stale background results are
  discarded when a refresh starts.
- The footer shows a rotating WSL2 progress loader (also when Windows animations are
  disabled) with the current stage and percentage; clicking it opens a detailed progress
  dialog with stage history and errors.
- Successfully updated host applications move directly into **Up to date** with their new
  version, display name and source instead of disappearing until the next refresh.

### Windows updates and uninstall

- Elevated Windows uninstalls no longer report failure when the uninstaller writes an
  error message but exits with code 0, and registry cleanup treats an already-removed key
  as success; path cleanup retries briefly for asynchronous NSIS uninstallers.
- Elevated PowerShell helpers launch hidden, so uninstall and package-manager updates no
  longer flash a console window.
- Chocolatey MSI updates (including `nodejs`/`nodejs.install`) pass Restart Manager
  properties so Windows Installer does not stall for up to a minute waiting to restart
  processes it cannot restart. The footer also shows an animated spinner while updates or
  uninstalls are running.

## v0.8.0 - 2026-12-21

### Language ecosystems

- Added host providers for `npm`, `nvm`, `cargo`, `pip`, `pipx`, `gem` and `go` on
  Windows and macOS; their packages join the scan inventory and **Up to date**, can be
  updated or uninstalled with command previews, and are never treated as unmanaged.
- Added the same ecosystems inside WSL2 distributions: global npm packages for the
  system npm and every nvm Node version, nvm Node versions, cargo installs, global pip
  distributions, pipx environments, gems and Go tools. Project checkouts, virtual
  environments and project `node_modules` are never inspected or updated.
- WSL ecosystem checks run from `$HOME`, ignore `/mnt` and project `node_modules`, clear
  project environment overrides, and use only a global base Python interpreter for pip.
- Update keys and GUI rows include the ecosystem target (for example the nvm Node
  version) so separate environments update independently; WSL rows show their manager and
  target.

### GitHub Releases and WSL rules

- GitHub profile rules can target a WSL distribution with `distro = "<name>"`. Without
  an explicit asset pattern Linux packages and archives are preferred, and installation
  requires a matching `sha256` rule or GitHub asset digest before installing as root
  inside the distribution.
- Rule sync and skip/upsert identity include `distro`, keeping host and WSL rules
  separate.

### Uninstall and GUI

- Fixed elevated Windows uninstalls reporting failure when the uninstaller wrote to
  stderr but exited with code 0; cleanup retries briefly so asynchronous NSIS uninstallers
  do not produce false "file in use" warnings.
- WSL ecosystem rows show manager and target labels, lock `pacman` per row and support
  uninstall previews for ecosystem packages.
- Updated English, Russian and Chinese documentation, README files, profile example and
  `llms.txt`.

## v0.7.0 - 2026-12-21

### Sources and unmanaged apps

- **No update source** is computed after every provider runs and excludes apps
  present in updates, skipped or up-to-date lists; it also matches normalized duplicate
  names such as `PowerShell` / `PowerShell 7.6.x`, ignores source-less ARP entries and
  filters inbox Microsoft AppX components.
- Fixed `winget` table parsing when wide columns collapse to single spaces (restoring
  rows such as Google Chrome) and fixed `winget list` parsing with an Available column.
- Explicit `winget` and `msstore` profile rules now check packages with `winget show`
  and manage apps that the winget upgrade table does not discover.
- **Find source** searches winget and Microsoft Store packages alongside GitHub, shows
  package candidates with source and version, saves the selected rule and checks the app
  immediately; package candidates stay visible when GitHub search fails.
- Unmanaged driver and OS-component rows explain how to update them through Windows
  Update, OEM/Intel/NVIDIA tools, Microsoft Store, Steam, Office Click-to-Run or the Edge
  updater.

### Desktop GUI and Windows runtime

- **No update source** is now a collapsible section matching WSL, Up to date, Skipped,
  Leftovers and Activity.
- Footer diagnostics, refresh and settings buttons share the same 32x32 size, icon
  size, hover style and 8px spacing; footer padding is symmetric.
- Fixed Windows build/dev issues: `providers::macports` is enabled on all platforms with
  macOS-only helpers gated, `lucide-solid` emits a Windows file URL for Vite/Solid, and
  leftover autostart scanning uses `map_or_else`.

## v0.6.0 - 2026-12-20

### Providers and scanning

- Scoop packages are discovered from `~/scoop` and global manifests, Chocolatey packages
  from `lib` `.nuspec` files, and MacPorts ports from `port installed`; they join the
  managed inventory and show their source in the GUI.
- Scoop, Chocolatey and MacPorts updates can be uninstalled through their package manager.
  Chocolatey upgrades and removals run elevated with one UAC prompt; MacPorts uses the
  administrator prompt.
- Orphaned-data review scan on Windows (`%APPDATA%`/`%LOCALAPPDATA%`) and scheduled-task
  checks for missing executables; new `cpc orphans [--json]` command.
- Windows blocker detection uses the Restart Manager API.

### GitHub sources, auth and sync

- `learn --asset` and a new GUI installer-asset dropdown store explicit choices in
  `assets` for the current `os-arch`; automatic selection stays unpinned.
- TUI adds a candidate picker and manual URL/`owner/repo` prompt when GitHub search is
  ambiguous or empty; matching tracks `updated_at` and adds description/platform bonuses;
  repository searches use the ETag cache.
- Gist sync retries concurrent remote changes, pushes after `skip`/`unskip` in CLI and
  TUI, shows the Gist link and last-sync summary, lists conflicts line by line, stores
  local settings with `0600` permissions, and adds a confirmed **Delete Gist** action.
- `doctor` checks the Windows Update drivers provider and shows the last provider error;
  token checks show the API reset time; Tauri login commands use the documented names.

### GUI, TUI and documentation

- The Leftovers header shows total space to free; Settings explains classic and
  fine-grained token scopes; the TUI footer reports profile sync errors.
- English, Russian and Chinese documentation updated, including contributor OAuth App
  registration.

## v0.5.1 - 2026-12-20

### Fixes

- Version checks handle macOS bundles that report a short version and numeric build
  separately (`5.1.1` + `10` matches release `5.1.1.10`) and no longer offer a false
  update for AmneziaVPN.
- Adding a GitHub source checks only the new rule instead of rescanning every provider
  and application; the result updates the list, unmanaged apps and tray count directly.
- Managed apps with no updates appear in **Up to date** with their source, so adding a
  source no longer makes the app disappear from the window.
- Skipped updates are listed in **Skipped** and can be restored individually;
  **Skip** and **Restore** show inline loaders and ignore repeated clicks.
- Cleaned leftovers are removed from the list immediately, review-only notes are
  informational instead of warnings, and already removed entries are pruned cleanly.

### Desktop GUI

- Action buttons now match the height of adjacent inputs.
- **Activity** starts collapsed and shares the same collapsible header style as WSL,
  **Up to date**, **Skipped** and **Leftovers**.
- Custom SVG and glyph icons were replaced with per-icon `lucide-solid` imports with
  tree-shaking; a small Solid 2 compatibility shim covers `splitProps`.

## v0.5.0 - 2026-12-19

### Diagnostics and source discovery

- The footer `doctor` badge is now a button: it opens a panel with every environment
  check, details and **Check again**; provider check errors are listed individually.
- **No update source** rows explain why an app has no known source and offer a `?` help
  button.
- Smarter GitHub lookup: CamelCase names are split into words, extra search queries are
  tried, repository owners are scored against publishers and `AmneziaVPN` finds
  `amnezia-vpn/amnezia-client`.
- **Find source** opens a repository picker with candidates (description, stars,
  language, last push, archived/fork badges), a manual GitHub URL or `owner/repo` field,
  and a preview of the latest release and compatible installer before saving.
- `cpc learn` accepts GitHub URLs and URLs with `.git`/release paths; ambiguous matches
  print richer candidates.

### GitHub authentication and API limits

- GitHub OAuth Device Flow with the built-in chipacabra OAuth App, plus personal access
  token fallback; the browser opens automatically with the one-time code.
- Tokens are stored in macOS Keychain or Windows Credential Manager; `GITHUB_TOKEN` and
  `GH_TOKEN` remain environment fallbacks. Secrets never enter the profile, logs,
  diagnostics or sync files.
- New **Settings** dialog: GitHub sign-in, token entry, account login, API quota and sign
  out.
- Unified GitHub client reports authentication and rate-limit errors with reset times;
  `cpc auth login|status|logout` and `cpc doctor` use the same account.

### Profile sync and platform assets

- Private GitHub Gist sync: **Sync across machines** in Settings can enable, link,
  sync now and disconnect; automatic pull before checks and push after `learn`/skip work
  in the GUI, CLI and TUI. Conflicts are listed without overwriting either profile.
- `assets` map in profile rules stores per-platform/per-architecture asset patterns
  (`macos-aarch64`, `windows-x86_64`, ...); legacy `asset` remains compatible. GitHub
  releases prefer the current CPU architecture.
- `cpc sync` understands `--gist` and `--id <gist-id-or-url>` alongside `--remote`.
- Documentation and READMEs updated in English, Russian and Chinese.

## v0.4.0 - 2026-12-18

Large release: daily UX, background checks, safer cleanup with undo and new providers.

- **Release notes** from GitHub Releases, Sparkle and the Mac App Store (`cpc show`,
  TUI `n`, GUI **i**).
- **Version skipping** per rule (`cpc skip`/`unskip`, GUI **Skip**, TUI `i`).
- **Blocking processes** detected on failed installs; CLI `--close-blockers`, TUI `c`,
  GUI **Close & retry**.
- **Unmanaged apps** (`cpc scan --unmanaged`, **No update source** section with
  **Find source**).
- **Tray / menu bar counter**: icon title and tooltip show the update count, menu has
  **Open chipacabra**, **Check for updates (N)** and **Quit chipacabra**; closing the
  window hides it to the tray.
- **`cpc doctor [--json]`**, `cpc check --json` with exit codes 0/10/1, `last-check.json`,
  `history.json` and `cpc history`, daily scheduler (LaunchAgent / Task Scheduler),
  native notifications, `cpc auto --mode notify|auto`, `auto = true` allowlist and
  `cpc upgrade --auto`.
- **Quarantine and undo**: removed files and `.reg` exports go to
  `<cache>/chipacabra/quarantine/<op-id>/`; `cpc undo [op-id]` and GUI **Undo** restore
  the latest cleanup. Auto-prune after 7 days or 512 MB.
- **Leftover explanations**: reason, approximate size and risk (`safe`, `review`,
  `risky`); `cpc leftovers [--json]`; orphaned autostart entries and macOS Library data
  (review-only) are detected.
- **New providers**: Scoop, Chocolatey, Microsoft Store (`winget --source msstore`) and
  MacPorts; provider merge priorities updated.
- Windows and macOS uninstall/cleanup paths now use quarantine where possible; docs
  updated in three languages.

## v0.3.1 - 2026-12-18

- Driver and update rows without a Windows Update version show `latest` and the release
  date instead of overflowing titles.
- Driver uninstall is back: third-party driver packages use
  `pnputil /delete-driver <oemNN.inf> /uninstall /force` through one UAC prompt; offers
  without an installed package are hidden in Windows Update.
- Uninstall previews show only meaningful notes; hardened cleanup and docs in three
  languages.

## v0.3.0 - 2026-12-18

- **WSL2 uninstall and leftovers**: per-package uninstall previews and cleanup of
  residual config and orphaned packages.
- **Windows drivers provider** through Windows Update Agent with installed driver
  comparison and one UAC prompt.
- **Profile sync** (`cpc sync --remote <path>` / `CHIPACABRA_SYNC_PATH`) with three-way
  merge and conflict reporting.
- **Reliable Windows uninstall**: machine-wide apps run through one elevation helper;
  MSI error 1605 falls back to direct cleanup; install directory inferred from the
  uninstaller path; operation logs recorded.
- **GUI refresh**: full-width progress loader with real stages, flat monolith layout,
  search moved next to the provider filter, collapsed WSL/Leftovers sections and no
  duplicate custom close button.

## v0.2.0 - 2026-12-18

- **WSL2 package updates** through `apt`, `dnf`, `pacman` and `zypper`; one distro
  failing does not stop the others.
- **WSL GUI section** with counter, package manager and per-distro update button; main
  Update and Select all only touch host apps.
- **Leftovers cleanup** for orphaned uninstall entries and broken shortcuts, with trash
  action and confirmation; stale entries no longer appear as updates.
- **Windows uninstall preview and execution** in the GUI; CLI/TUI show `wsl:<distro>`
  updates and leftover lines.

## v0.1.1 - 2026-12-18

- **Mac App Store reliability**: when `mas` hangs after downloading a package, install
  the saved `.pkg` with `/usr/sbin/installer`, restore the receipt and verify the
  installed version; stop stale `mas` processes.
- Automatic **`mas` installation** via Homebrew when missing; fixed elevated `mas`
  environment.
- Failed updates stay retryable and successful rows disappear without a full rescan;
  Sparkle retries and cached fallback; GUI provider filter, full-width errors, long and
  comma-separated version handling and larger trash icon.

## v0.1.0 - 2026-12-17

- First public release: Windows scanner (registry, Program Files, AppX/MSIX), `winget`
  provider, GitHub Releases provider and `cpc learn` profile rules, installer
  verification, CLI and TUI; binary renamed to `cpc`.
- macOS support: `.app`/Spotlight/`system_profiler` inventory, Homebrew casks and
  formulae, Mac App Store, Sparkle appcasts, native application icons, macOS uninstall
  preview with selective leftovers and one administrator prompt.
- Desktop GUI (Tauri v2 + SolidJS) for Windows and macOS with opaque window and native
  macOS overlay title bar; `apps.toml` profile and sync-ready layout.
