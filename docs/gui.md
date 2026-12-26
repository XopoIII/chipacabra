# Desktop GUI and uninstall

English · [Russian](ru/gui.md) · [Chinese](zh/gui.md)

The desktop window lives in `crates/chipacabra-gui`: a Tauri v2 host with a SolidJS 2
and Vite frontend in `ui/`. It is a separate workspace so the Tauri/WebView dependencies
do not enter the core crates.

## Installing

The Quick start command in the README installs the desktop app together with the `cpc`
CLI from GitHub Releases. On macOS, `chipacabra.app` is copied to `/Applications` (or
`~/Applications` when `/Applications` is not writable). On Windows, the per-user NSIS
installer creates Start menu and desktop shortcuts. On Linux, `install.sh` installs
`cpc` and `chipacabra-gui` into `~/.local/bin` and adds a desktop entry under
`~/.local/share/applications`; a `.deb` package is also published. After installing,
both scripts ask what to launch: the desktop app, `cpc tui`, or nothing; set
`CHIPACABRA_LAUNCH=gui|tui|none` to skip the prompt. The macOS app is ad-hoc signed and
the Windows installer and Linux archives are unsigned, so Gatekeeper and SmartScreen may
warn.

## Building and running

Requirements: Rust toolchain, Node.js 22.12 or newer (CI uses Node 24) and the Tauri
platform prerequisites (WebView2 on Windows, Xcode command line tools on macOS, and
`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`,
`librsvg2-dev`, `patchelf`, `libxdo-dev` and `libssl-dev` on Linux).

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # development (macOS / Linux / Git Bash)
./ui/node_modules/.bin/tauri build      # bundle
```

On Windows cmd or PowerShell use `ui\node_modules\.bin\tauri.cmd dev`. The Tauri
configuration is `crates/chipacabra-gui/tauri.conf.json`; it runs `npm run dev` or
`npm run build` in `ui/` before starting. The bundle target is `app`: `tauri build`
produces a macOS `.app` in `target/release/bundle/macos`; `tauri build --bundles nsis` on
Windows produces the NSIS installer in `target/release/bundle/nsis`; `tauri build --bundles deb` on Linux produces a `.deb` in `target/release/bundle/deb`.

Frontend tests:

```sh
cd crates/chipacabra-gui/ui
npm test
npm run test:coverage
```

## The window

- One opaque desktop window (960×660 by default, minimum 600×520) with an Obsidian
  Minimal theme (`#0e0e13` dark / `#f4f4f8` light) and a System / Dark / Light selector
  in **Settings**. Transparency stays off on purpose so WebView2 keeps subpixel text
  antialiasing. On macOS the window uses a native overlay titlebar with a draggable
  strip.
- Three-pane layout: a left **Navigation rail** with live counters for **Updates**,
  **System**, **Apps**, **Cleanup** and **Activity** (plus WSL2 background scan status,
  **Undo cleanup**, **Doctor** and **Settings**), a central workspace with a unified
  toolbar (live filter, provider filter, flat/provider grouping and refresh) and bottom
  action bar, and a right **Inspector** panel that folds into a slide-over drawer below
  840 px.
- **System** is a separate top-level tab for operating-system updates: Windows Update
  and drivers, macOS `softwareupdate`, Linux distribution packages and firmware, and
  Flatpak runtimes. System rows can be installed from the tab (or in a batch) and
  inspected, but they cannot be skipped or uninstalled and ignore profile skip rules.
  Updates that are already installed/staged and only waiting for a system reboot are
  badged **Restart pending** with selection and re-install disabled.
- Keyboard shortcuts: `/` or `⌘K`/`Ctrl+K` focuses search, `1`–`5` switches sections
  (Updates, System, Apps, Cleanup, Activity), `⌘R`/`Ctrl+R` refreshes, and `Esc` closes
  open dialogs, popovers or the slide-over inspector.
- A self-update check runs automatically on start. When a newer desktop release is
  available, a banner offers to download and install it with progress and restart the
  app; checks for an installed `cpc` CLI update run in the background and are surfaced
  in Settings. Automatic check failures stay quiet; manual checks show errors.
- Clicking a row focuses it in the **Inspector** without toggling selection; checkboxes
  select host rows for batch installation, while each host row also exposes quick
  **Update** and **Skip** actions. Versions are rendered in monospace with tabular
  numbers, build metadata after `+` hidden in the row and shown in the Inspector, and
  major bumps highlighted.
- The **Inspector** displays rich package details from `chipacabra-core`: publisher,
  provider and package ID (one-click copy), discovery source, bundle ID, install path
  with **Reveal in file manager**, raw versions when build metadata is present, a
  copyable `cpc update` CLI command, and inline release notes with **Open release page**.
  Both pending updates and **Up to date** apps can be uninstalled from the Inspector.
- **Apps** combines **Up to date**, **WSL2** and **No source** behind a segmented filter
  (`All` / `Up to date` / `WSL2` or **System** on Linux / `No source`); the toolbar provider
  filter also offers **WSL2** (or **System** on Linux) and **No source** alongside host
  providers. On Linux the **System** accordion lists distribution packages such as
  `linux · apt`. Host apps scroll in the main area
  while **WSL2** (with rows showing their distribution) and **No source** are collapsible
  accordions docked above the bottom action bar, so their headers stay visible and their
  rows match the width of host app rows. Unmanaged apps explain why no source covers them and offer
  **Find source**, opening a picker with package manager candidates, ranked GitHub
  repositories and a manual URL/`owner/repo` preview with optional platform asset
  selection. **Add source** writes the rule via `learn` only after validation.
- **Cleanup** lists detected leftovers with detection reason, approximate size, risk
  tag and total cleanable space; cleaning moves items to quarantine, and the quarantine
  is pruned automatically on start (7 days / 512 MB), with **Undo cleanup** in the
  navigation rail (`cpc undo`). Below the leftovers, **Source cleanup** clears provider
  caches, old package versions and logs, Cargo `target/` build directories, browser and
  editor caches, files older than 7 days in the user temporary directory and user logs;
  Windows adds browser profile caches, Zed/VS Code caches, crash dumps, the npm cache in
  `%LOCALAPPDATA%\npm-cache`, the GUI webview cache and system caches (Windows Update,
  Delivery Optimization and error reports with one administrator prompt); WSL2
  distributions offer APT/DNF/Pacman/Zypper caches and unused packages plus npm, nvm,
  pip, uv, pnpm, Cargo, gem, Go and goimports caches; on macOS simulator dyld caches and
  system diagnostic logs use one administrator prompt; on Linux APT/DNF/Pacman/Zypper
  caches and unused packages, unused Flatpak runtimes and the GUI cache under
  `~/.cache/chipacabra-gui` are offered.
- **Activity** is seeded on start from `history.json` (`cpc history`) and records
  installs, uninstalls, skipped versions and cleanups with selectable details and a
  **Reveal log** shortcut. When an install fails because a process is running, a banner
  names the blocker and offers **Close & retry**.
- Clicking **Doctor** in the rail opens **Environment diagnostics** with every
  `cpc doctor` check, status and **Check again**; provider check errors appear in an
  expandable warning banner.
- **Settings** groups **Appearance** (System / Dark / Light theme and pixel-art
  Chupacabra **Icon color**: Auto monochrome / Mint / Coral / Blue, updating the
  sidebar mark, macOS Dock and menu bar template, and Windows/Linux tray and window
  icon live, shared with the TUI and CLI), **Language** (System /
  English / Russian / Simplified Chinese), **GitHub** (OAuth Device Flow login,
  personal access token, signed-in login and API quota, sign out; tokens stay in the
  OS keychain), **Sync across machines** (enable or link a private GitHub Gist,
  **Sync now**, **Disconnect** and confirmed **Delete Gist**) and updates: the desktop
  app itself (signed Tauri updater on Windows/macOS, signed release manifest on Linux)
  and an installed `cpc` CLI executable. Both show the current and available version,
  download progress and an install action. The interface follows
  the system locale by default, falls back to English for unsupported locales, and
  the override is stored locally; all GUI text and backend-authored messages update
  immediately. On Linux administrator prompts use `pkexec` (or `sudo` when launched from a
  terminal). On macOS a **Touch ID** card can enable `pam_tid.so` in
  `/etc/pam.d/sudo_local` so administrator prompts and App Store updates use the
  fingerprint instead of the password; without it the password prompt remains.
  Selected App Store updates share one administrator prompt, and failed updates stay in
  the list with a summary naming each error. When sync is enabled, the app
  pulls before checks and pushes after learned rules and skip changes; a failed pull
  shows a **Profile sync failed** notice without blocking updates.
- The app lives in the system tray / menu bar with a live update counter: the icon title
  shows the number on macOS/Linux panels, the tooltip on Windows, and the menu item reads
  **Check for updates (N)** everywhere. Left-clicking the icon opens and focuses the
  window; its menu has **Open chipacabra**, **Check for updates** and **Quit chipacabra**.
  Closing the window hides it to the tray instead of quitting; use **Quit chipacabra** in
  the tray menu to exit.
- The profile is read from a local `apps.toml` when one exists, otherwise from
  `~/Library/Application Support/dev.chipacabra.gui/apps.toml` on macOS.

## WSL section

WSL2 updates are not mixed into the host list. They appear below it as a separate,
collapsed-by-default section per distribution, with the manager name(s), a counter and
its own **Update N in <distro>** action. In **Apps**, installed WSL2 packages are
collapsed into a WSL2 accordion docked above the action bar and grouped by distribution;
rows show `WSL · <manager>` and the ecosystem variant target when present (for example
the nvm Node version). The main **Update** button and **Select all** only act on host
applications. WSL packages can be uninstalled from the expanded list through a preview
of the package-manager or ecosystem command; GitHub-installed WSL packages are managed
manually. See [WSL2 updates](wsl.md). WSL2 is Windows-only; on Linux the same accordion
is labeled **System** and lists distribution packages.

## Uninstall previews

Choosing uninstall opens a preview and an inline confirmation first. Inline
confirmations for leftovers and source cleanup show the cancel cross in a reserved slot
to the left of the confirm button, so the button keeps its position and size.

- **Windows** (`portable_plan`): shows the uninstaller command derived from
  `QuietUninstallString`, the MSI product code or the adapted `UninstallString`
  (`msiexec`, Inno Setup, NSIS, or an AppX command using `Get-AppxPackage ...
  Remove-AppxPackage`). Scoop (`scoop uninstall`), Chocolatey (`choco uninstall`,
  elevated) and MacPorts (`port uninstall`, administrator prompt) packages use their
  package manager directly. After the uninstaller succeeds, chipacabra removes the original
  uninstall registry key if it remains, the install directory (only strictly inside
  Program Files / LocalAppData Programs or `/Applications` roots), matching top-level
  temp entries and matching `.lnk` shortcuts.
- **Windows drivers**: the preview shows `pnputil /delete-driver <oemNN.inf>
  /uninstall /force` when a third-party driver package is bound to the device. If the
  update is only an offer with no installed third-party package, the preview explains
  that confirming hides the offer in Windows Update. Both actions require one UAC
  prompt; removing a driver package can disable the device until Windows installs a
  driver again.
- **macOS**: previews discovered leftovers grouped by kind — caches, preferences,
  application support, containers, group containers, application scripts, saved state,
  HTTP storage, WebKit data, logs, launch agents/daemons, privileged helpers, temp
  files, installer receipts, privacy permissions and cask zap items. Risky shared items
  are unchecked by default and marked; items are removed selectively, with one
  administrator prompt when system folders are involved.
- **Linux**: the preview shows the owning distribution package (`dpkg-query -S`,
  `pacman -Qo` or `rpm -qf`) and removes it with the package manager, removes Flatpak
  applications with `flatpak uninstall` and Snap packages with `snap remove`, or
  quarantines user-local desktop entries and binaries under `~/.local`. Privileged
  commands use `sudo` or `pkexec`; chipacabra never runs as root.
- **Windows elevation**: when an uninstall entry is machine-wide (HKLM), the uninstaller
  lives under `Program Files`, or the install directory does, chipacabra runs the
  uninstaller and machine-wide cleanup through one elevated PowerShell helper and shows
  a single UAC prompt. An MSI product unknown to Windows Installer (`msiexec` exit code
  1605) falls back to removing the files and uninstall entry directly with a warning.
  When `InstallLocation` is missing, the install directory is derived from the
  uninstaller path.
- A failed uninstaller stops before cleanup. Its exit code and a short explanation are
  shown in the error. Paths outside safe install roots are reported in `kept_paths`,
  best-effort cleanup failures in `warnings`.
- Uninstall and leftover cleanup write an operation log; the footer tooltip shows its
  path.

## Leftovers section

Orphaned uninstall entries (whose recorded files are gone), broken `.lnk` shortcuts in
the Start menu and on the desktop, WSL residual config or orphaned packages, Linux residual config or orphaned packages
(`linux-config` / `linux-orphan`), orphaned
autostart entries (LaunchAgents/daemons, Windows Run values and scheduled tasks) and
review-only application data under `~/Library` or Windows `AppData` are listed in a
**Leftovers** section. Review-only data is also available separately as `cpc orphans`. They are excluded from the update list. Each row has a
trash action with inline confirmation; cleaning removes the stale registry key, leftover
directory inside a safe root, matching temp files and shortcuts, or purges/removes the
WSL package. A missing permission shows a warning and keeps the row so it can be retried.
Items marked `risky` (orphan folders containing user documents, databases, keys or
nested executables) are never selected in bulk and require explicit per-item
confirmation; if quarantine or registry export fails, the item stays in place and
a warning is shown instead of permanent deletion.
In the CLI the same items are printed by `cpc check` as `leftover` lines.
