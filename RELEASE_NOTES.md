# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)

## chipacabra v0.4.0

Large release: daily UX, background checks, safer cleanup with undo and new providers.

### Updates and applications

- **Release notes** from GitHub Releases, Sparkle and the Mac App Store are exposed as
  `release_notes` and `release_url`: the GUI **i** button, TUI `n` and
  `cpc show <package> [--json]` display notes, date and link.
- **Version skipping** via `skip` in the profile: `cpc skip <package>`,
  `cpc unskip <package>`, GUI **Skip** and TUI `i`. A skipped version is withheld until a
  different version is released.
- **Blocking processes** are detected after a failed install on Windows and macOS;
  `--close-blockers`, the TUI `c` key and GUI **Close & retry** close them and retry.
- **Unmanaged applications** appear in `cpc scan --unmanaged` and the GUI
  **No update source** section with **Find source**.
- **Tray / menu bar counter**: the icon title and tooltip show the number of updates,
  the menu has **Open chipacabra**, **Check for updates (N)** and **Quit chipacabra**;
  closing the window hides it to the tray.

### Automation and diagnostics

- **`cpc doctor [--json]`** checks provider tools, GitHub credential, cache, last
  snapshot and scheduler; the GUI shows a footer indicator.
- **`cpc check --json`** saves a snapshot with updates, leftovers, errors and unmanaged
  apps; exit codes are `0` (up to date), `10` (updates available), `1` (provider error).
- **History** in `history.json` and `cpc history [--json]`; the GUI seeds Activity from
  it on start.
- **Scheduler**: `cpc schedule enable --at HH:MM [--mode notify|auto]`, `disable`,
  `status`; macOS LaunchAgent or Windows Task Scheduler, run as the current user.
- **Notifications** through macOS `osascript` and Windows toast via PowerShell.
- **`cpc auto --mode notify|auto`** and **`cpc upgrade --auto`**: unattended runs install
  only rules with `auto = true` after the usual signature and SHA checks.

### Safety and rollback

- **Quarantine and undo**: removed files and `.reg` exports of deleted registry keys go
  to `<cache>/chipacabra/quarantine/<op-id>/` with `manifest.json`; `cpc undo [op-id]`
  and GUI **Undo** restore the latest (or named) cleanup. Pruned after 7 days or 512 MB.
- **Leftover explanations**: every leftover has a reason, approximate size and risk
  (`safe`, `review`, `risky`); `cpc leftovers [--json]` and the GUI show them.
- **Orphaned data**: LaunchAgents/LaunchDaemons and Windows Run entries pointing at
  missing programs are detected, plus macOS `~/Library` folders named like bundle ids
  without an installed app (review only).
- Cleanup and uninstall on macOS and Windows use quarantine where possible.

### Providers

- **Scoop** (Windows): `scoop status`, update with `scoop update`.
- **Chocolatey** (Windows): `choco outdated -r`, update with `choco upgrade`.
- **Microsoft Store** (Windows): `winget --source msstore` without UI automation.
- **MacPorts** (macOS): `port -q outdated`, update with `port upgrade` with
  administrator rights.
- Merge priorities: `brew`/`winget` -> `scoop`/`chocolatey`/`macports`/`msstore`/
  `appstore` -> `sparkle` -> `github` -> `wsl` -> `drivers`.

### Important

- Binary builds are not attached to the release; build them from source with
  `cargo build` and `tauri build`.
- Documentation is available in English, Russian and Chinese.
- `cpc check` now exits with code `10` when updates are available; scripts expecting
  `0` in that case need updating.

See the full history in [CHANGELOG.md](CHANGELOG.md).
