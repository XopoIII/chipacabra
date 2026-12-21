# Desktop GUI and uninstall

English · [Russian](ru/gui.md) · [Chinese](zh/gui.md)

The desktop window lives in `crates/chipacabra-gui`: a Tauri v2 host with a SolidJS 2
and Vite frontend in `ui/`. It is a separate workspace so the Tauri/WebView dependencies
do not enter the core crates.

## Building and running

Requirements: Rust toolchain, Node.js 22.12 or newer (CI uses Node 24) and the Tauri
platform prerequisites (WebView2 on Windows, Xcode command line tools on macOS).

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
produces a macOS `.app` in `target/release/bundle/macos`.

Frontend tests:

```sh
cd crates/chipacabra-gui/ui
npm test
npm run test:coverage
```

## The window

- One opaque window (580×680 by default, minimum 480×520) with a solid
  `#f3f3f3`/`#202020` ground and system light/dark variables; the content is a flat
  monolith with no inner rounded card or footer divider, and no custom close button.
  Transparency is off on purpose: it costs subpixel text antialiasing. On macOS the
  window uses a native overlay titlebar with a draggable strip.
- Visual reference is the Windows 11 Start menu. A search button sits left of the
  provider filter menu next to Select all; pressing it expands a search input below the
  section controls. While checking, a full-width progress bar shows the real stage
  (system-specific: winget/WSL/drivers on Windows, Homebrew/App Store/Sparkle on macOS)
  with an approximate percentage.
- Updates are a horizontal list laid out as a fixed grid: native/monogram icon, name,
  provider, installed version with release date, arrow, available version with release
  date, and an uninstall button. Build metadata after `+` is hidden in the row and kept
  in the tooltip. Dates appear when the provider knows them (`YYYY-MM-DD`).
- A two-column Activity list records installs, uninstalls and leftover cleanups; the
  footer shows the status and one accent **Update N** button. Failed updates stay in the
  list and can be retried.
- Each row has a **Skip** action that adds the offered version to the rule's `skip`
  list. Rows whose provider publishes notes (GitHub, Sparkle, App Store) also show an
  **i** button opening release notes, date and link. When an install fails because a
  process is running, a notice names the blocker and offers **Close & retry**.
- A **No update source** section lists installed apps no provider can update, with a
  `?` button explaining why there is no source and a **Find source** button. Find source
  opens a GitHub picker with ranked candidates (description, stars, language, last push,
  archived/fork badges) and a field for a GitHub URL or `owner/repo`. Choosing a
  repository previews the latest release and compatible installers for the current
  platform; an optional installer dropdown stores an explicit asset in `assets` for the
  current `os-arch` (automatic stays unpinned). **Add source** writes the rule via
  `learn` only after the repository and release are validated.
- On start the Activity list is seeded from `history.json` (`cpc history`), and the
  footer diagnostics badge summarizes `cpc doctor` results. Click it to open a panel with
  every check, its status and details, plus **Check again**; provider check errors are
  listed with their details too.
- The footer gear button opens **Settings**. Its **GitHub** section signs in through
  OAuth Device Flow (shows the one-time code and opens GitHub) or accepts a personal
  access token, shows the signed-in login and API quota, and signs out. Tokens are kept
  in the OS keychain, never in the profile or sync file.
  The **Sync across machines** section below it enables a private GitHub Gist, links an
  existing Gist id or URL, runs **Sync now**, or disconnects locally. The linked Gist
  shows its URL and the time and rule counts of the last sync; **Delete Gist** is a
  separate confirmed action that removes the Gist on GitHub. Conflicts are listed line
  by line. When enabled, the app pulls before checks and pushes after learned rules and
  skip changes; a failed pull appears as a **Profile sync failed** notice without
  blocking the update list.
- Leftover rows show the detection reason, approximate size and risk badge (review
  items); the section header shows the total space that will be freed. While the
  quarantine has entries the footer gets an **Undo** button, restoring the latest
  cleanup (`cpc undo`).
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
its own **Update N in <distro>** action. Rows show `WSL · <manager>` and the ecosystem
variant target when present (for example the nvm Node version). The main **Update**
button and **Select all** only act on host applications. WSL packages can be uninstalled
from the expanded list through a preview of the package-manager or ecosystem command;
GitHub-installed WSL packages are managed manually. See [WSL2 updates](wsl.md).

## Uninstall previews

Choosing uninstall opens a preview and an inline confirmation first.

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
the Start menu and on the desktop, WSL residual config or orphaned packages, orphaned
autostart entries (LaunchAgents/daemons, Windows Run values and scheduled tasks) and
review-only application data under `~/Library` or Windows `AppData` are listed in a
**Leftovers** section. Review-only data is also available separately as `cpc orphans`. They are excluded from the update list. Each row has a
trash action with inline confirmation; cleaning removes the stale registry key, leftover
directory inside a safe root, matching temp files and shortcuts, or purges/removes the
WSL package. A missing permission shows a warning and keeps the row so it can be retried.
In the CLI the same items are printed by `cpc check` as `leftover` lines.
