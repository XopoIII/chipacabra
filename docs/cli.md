# CLI and TUI

English · [Russian](ru/cli.md) · [Chinese](zh/cli.md)

The `cpc` binary comes from the `chipacabra-cli` crate. It is a thin frontend over
`chipacabra-app` (which builds on `chipacabra-core`): scanning, checking, installing,
cleanup, removal, diagnostics and settings work the same way in the CLI, TUI and GUI.

## Commands

```text
cpc [--profile <path>] <command>
```

`--profile` is global and defaults to `apps.toml` in the current directory. A missing
profile file is treated as an empty profile.

| Command | What it does |
| --- | --- |
| `cpc` | Prints help. |
| `cpc --version` | Prints the version. |
| `cpc scan [--json]` (alias `cpc apps`) | Lists installed applications. The table is tab-separated: name, version, source, detail. `--json` prints the full inventory JSON. `--unmanaged` keeps only apps no provider or profile rule can update. |
| `cpc check [--json]` | Runs every configured provider and prints offered updates and cleanup leftovers. `--json` prints the snapshot (with unmanaged apps and error strings). Saves `last-check.json`. Exits 10 when updates are available, 1 when a provider failed, 0 otherwise. |
| `cpc show <package> [--json]` | Prints release details and notes for one offered update: versions, release date, link and notes. `--json` prints the update as JSON. |
| `cpc skip <package>` | Adds the offered version to the rule's `skip` list in the profile and pushes it when Gist sync is enabled; a newer version is offered again. |
| `cpc unskip <package>` | Clears skipped versions for rules whose `id` matches the package and pushes the profile when Gist sync is enabled. |
| `cpc upgrade --id <package>` | Runs `check`, then installs the update whose package id matches. |
| `cpc upgrade --all` | Runs `check`, then installs every offered update one by one. |
| `cpc upgrade --auto` | Installs only updates allowed by a matching rule with `auto = true`. |
| `cpc self-update [--check] [--yes] [--json]` | Checks the signed release manifest for a newer `cpc` (Windows, macOS and Linux), downloads the CLI archive, verifies its SHA-256 and Minisign signature and atomically replaces the running binary. `--check` only reports availability and exits 10 when an update exists; non-interactive installs require `--yes`; development builds are refused. |
| `cpc auto [--mode notify\|auto]` | Unattended scheduled entry point: saves the snapshot, then notifies about available updates (`notify`, default) or installs allowlisted ones and notifies the result (`auto`). |
| `cpc auth login [--token-stdin]` / `status` / `logout` | Signs in with GitHub Device Flow or a personal access token from stdin, shows the account and API quota, or removes the stored token. |
| `cpc doctor [--fix] [--json]` | Checks provider tools, GitHub account, cache, last snapshot and scheduler. `--fix` applies safe automatic fixes (cache directory, default notification schedule, follow-up check, macOS `mas`). Exits 1 when a check fails. |
| `cpc leftovers [--json]` | Scans and prints cleanup leftovers without provider checks: name, kind, risk, size, reason and id. `--json` prints the full JSON array. |
| `cpc clean [--id <id>]... [--all] [--include-review] [--dry-run] [--yes] [--json]` (alias `cleanup`) | Shows a leftover cleanup plan and moves selected items to quarantine after confirmation. Without a selection it prints the plan; `--all` selects safe items, `--include-review` adds review-risk items; explicit `--id` may select any item, including risky ones, after confirmation. Risky items (orphan folders containing documents, databases, keys or executables) are never selected by `--all`. A failed quarantine keeps the item in place. Non-interactive terminals require `--yes`. |
| `cpc maintenance [--provider <p>]... [--id <action>]... [--dry-run] [--yes] [--json]` | Previews and runs source cache cleanup actions (`brew.cleanup`, `npm.cache`, `storage.*`, `chipacabra.logs`, `linux.*`, `flatpak.unused`, WSL caches and others). Without `--provider` all known providers are previewed. |
| `cpc uninstall <name\|package\|key> [--leftover <id>]... [--dry-run] [--yes] [--json]` | Checks installed software, resolves one application, shows the uninstall plan and removes it after confirmation. macOS leftovers can be selected with `--leftover`; by default the plan defaults are used. On Linux the owning distribution package, Flatpak or Snap removes the application, and user-local desktop entries under `~/.local` are quarantined. || `cpc quarantine [--json]` | Lists quarantined cleanup operations (id, creation time, label and item count). |
| `cpc orphans [--json]` | Lists only review-only orphaned application data under `~/Library` or Windows `AppData` with evidence and size; `--json` prints the JSON array. |
| `cpc storage [--path <dir>] [--limit N] [--files <MB>] [--json]` | Shows the largest directories under the chosen path (home by default) and, with `--files`, the largest files above the given size in MB; `--json` prints the same data as JSON. |
| `cpc undo [op-id]` | Restores the newest (or named) quarantined cleanup operation: puts files back and imports registry exports. |
| `cpc history [--json]` | Prints recorded install/uninstall/cleanup history (newest last). |
| `cpc schedule enable --at HH:MM [--mode notify\|auto]` | Installs a per-user daily scheduled run (macOS LaunchAgent, Windows Task Scheduler or Linux systemd user timer). |
| `cpc schedule disable` / `cpc schedule status` | Removes the schedule / shows whether it is installed. |
| `cpc tui` | Opens the interactive terminal UI with Updates, System, Apps, Cleanup, Maintenance, Activity and Doctor sections. |
| `cpc sync [--remote <path>] [--gist] [--id <gist-id-or-url>] | Three-way merges the local profile with a synced folder or a private GitHub Gist (configured in settings when no flag is given). |
| `cpc learn <name> [owner/repo]` | Adds or updates a GitHub rule in the profile. Without a repository, searches GitHub and picks a confident match. |

### Options

- `cpc learn` first checks the installed application's bundled `app-update.yml` when it
declares `provider: github` with `owner`/`repo`; the repository is still validated against
the GitHub API and must have a release asset for this platform before a rule is saved.
`cpc learn` also accepts `--asset <substring>` (asset name filter) and
  `--silent-args <args>` (arguments for a silent install). An explicit `--asset`
  is stored in `assets` under the current `os-arch` key, leaving other platforms
  untouched.
- `cpc upgrade` requires one of `--id`, `--all` or `--auto`; flags can be combined.
  `--allow-publisher-change` and `--allow-weaker-evidence` confirm manual installs whose
  publisher identity or cryptographic evidence is weaker than the previous verified
  release; automatic runs never accept either change.
  `--close-blockers` closes processes belonging to the application when an install
  fails and retries once; on an interactive terminal it asks first. Without it, the
  blocking processes are printed with a hint.
- Exit codes for `cpc check`: `0` means no updates, `10` means updates are available,
  `1` means at least one provider failed (details on standard error).
- `cpc schedule enable` resolves the profile and executable to absolute paths and
  invokes `<cpc> --profile <path> auto --mode <mode>` daily at the given local time.
  The job runs as the current user; no administrator rights are needed. `cpc auto`
  uses the same `GITHUB_TOKEN`/`GH_TOKEN` environment as normal checks, so set the
  token in the environment the scheduler inherits (or omit it, which still works). On
  Linux the schedule is a systemd user timer (`chipacabra.timer`) and requires a working
  `systemctl --user` session.
- On Linux, privileged package-manager operations run one command at a time through
  `sudo` (after an interactive `sudo -v` prompt in a terminal) or `pkexec`; chipacabra
  itself never runs as root, and a non-interactive run needs cached sudo credentials or
  polkit.
- `cpc history` prints tab-separated lines: unix timestamp, action (`install`,
  `uninstall`, `cleanup`), `ok`/`failed`, name, detail. History is kept in
  `<cache>/chipacabra/history.json` (last 200 entries).
- `cpc clean`, `cpc maintenance` and `cpc uninstall` print data on standard output and
  progress/warnings on standard error. `--dry-run` prints the plan only; without a TTY
  they require `--yes` before making changes. All three support `--json`.

## Output of `check`

One line per update, tab-separated:

```text
7-Zip	24.09 -> 26.02	7zip.7zip	[winget]
ripgrep	14.1.0 -> 14.1.1	BurntSushi/ripgrep	[github]
curl	8.5.0-1 -> 8.5.0-2	curl	[wsl:Ubuntu]
```

- The provider column is `[provider]`, or `[wsl:<distro>]` for packages inside a WSL2
  distribution. Host Linux packages use `[linux]`, `[flatpak]` or `[snap]`.
- Leftovers found during the same scan are printed as
  `leftover<TAB>name<TAB>kind<TAB>detail`, where `kind` is `app` (an orphaned uninstall
  entry), `shortcut` (a broken `.lnk`), `wsl-config` (apt residual configuration),
  `wsl-orphan` (an orphaned WSL dependency), `linux-config` (a removed Linux package with residual configuration), `linux-orphan` (an orphaned Linux dependency), `autostart` (LaunchAgent/daemon, Windows
  Run value or scheduled task pointing at a missing program) or `orphan-data`
  (review-only orphaned application data under `~/Library` or Windows `AppData`).
- Provider errors go to standard error as `error: ...`; a failed rule does not hide the
  updates other rules found. If any provider failed, `check` exits non-zero.
- When nothing is available, `check` prints `everything is up to date`.

`upgrade` prints `upgrading <name> (<package>)`, then `done: <package>` or
`failed: <name> (<package>): <error>` per item, and `log: <path>` when a log file was
created.

## TUI

`cpc tui` runs checks and mutating operations on worker threads through
`chipacabra-app` and reports progress over a shared channel. On wide terminals it uses
an adaptive 3-zone layout matching the desktop GUI: left Navigation Rail with live
counts, central Workspace with Toolbar and Action Bar, and a live right Inspector panel
(collapsible with `I`). Mouse clicks and scroll wheel are enabled by default and can be
toggled in Settings. Mouse clicks cover the rail, tabs, rows, checkboxes and action bar
buttons; the wheel scrolls lists, the Inspector and open modal lists. Clicking outside a
non-destructive modal closes it.

Primary sections: `Updates`, `System`, `Apps`, `Cleanup` (Leftovers + Source cleanup),
`Activity`. `System` lists operating-system updates (Windows Update and drivers, macOS
`softwareupdate`, Linux distribution packages and firmware, Flatpak runtimes); system
rows can be installed but never skipped or uninstalled, and updates already staged for
a reboot are marked `restart pending` and cannot be selected or re-installed. Switch
with `1`–`5` or `Tab` / `Shift+Tab`, and open `Doctor` (`d`), `Settings` (`s`),
`Quarantine / Undo` (`z`), `Session log` (`L`) or `Help` (`?`) from anywhere.

| Key | Action |
| --- | --- |
| `1`–`5`, `Tab`, `Shift+Tab` | Switch primary sections. |
| `[`/`]` or `Left`/`Right` | Switch sub-tabs in Apps (`All`/`Up to date`/`WSL2` or `System` on Linux/`No source`) and Cleanup (`Leftovers`/`Source cleanup`). |
| `Up`/`Down` or `k`/`j` | Move the cursor. |
| `J`/`K` | Scroll the right Inspector panel. |
| `PageUp`/`PageDown`, `Home`/`G` | Jump by 10 rows or to the first/last row. |
| `Space` / `a` | Toggle selection of the current row / all visible selectable rows (non-risky in Cleanup). |
| `/` or `Ctrl+K` | Start editing the live search filter (`Enter` applies, `Esc` clears). |
| `p` / `g` | Cycle provider filter / toggle Flat vs By-provider grouping (Updates and System). |
| `u` | Updates / System: install selected (or highlighted) updates. Cleanup: clean leftovers / run maintenance. Never uninstalls. |
| `i` | Updates: skip or restore the highlighted update (not available for System updates). |
| `x` | Updates / Apps: uninstall selected or highlighted application(s) via the interactive Uninstall Preview modal (with selectable leftovers on macOS). |
| `n` / `Enter` | Details / release notes / toggle group header / Find Source for unmanaged apps. |
| `o` / `e` / `y` | Open release URL in browser / reveal install path / copy CLI upgrade command (OSC 52). |
| `r` / `R` | Refresh current section / retry failed updates. |
| `d` / `s` / `z` | Open Doctor diagnostics (`f` fixes), Settings (Check for updates, Theme, Icon color, Language, Mouse, GitHub, Gist Sync, Scheduler), or Quarantine/Undo picker. |
| `U` | Open the cpc self-update modal (an automatic startup check shows a banner and a rail action when a newer release exists). |
| `I` / `L` / `?` | Toggle right Inspector / open session log / open shortcuts help. |
| `Esc` / `c` | Clear filters, close modal, cancel running operation, or close blocking processes and retry. |
| `q` / `Ctrl-C` | Quit; waits for a running operation to finish. |

Settings (`s`) lets you switch between `Terminal (ANSI)` (default), `One Dark` and
`One Light` themes, pick the pixel-art Chupacabra **Icon color** (`Auto` adaptive
monochrome, `Mint`, `Coral`, `Blue` — rendered with Unicode half-blocks in the
Navigation Rail and in `cpc` / `cpc doctor` banners and shared with the desktop GUI),
pick the interface language (`System`, `English`, `Russian`, `Simplified Chinese`),
toggle mouse support, sign in to GitHub (OAuth Device Flow or PAT), manage
GitHub Gist profile sync, enable or disable the daily scheduler, and check for `cpc`
updates. The self-update modal (`U`, or **Check for updates** in Settings) verifies the
signed release manifest, downloads the archive with progress and installs the new `cpc`
binary; the new version is used after restarting `cpc`. The TUI also checks for updates
once at startup and shows a non-blocking banner when one is available.

Every mutating operation writes an operation log to
`<cache>/chipacabra/logs/operations-<timestamp>-<pid>.log` with elapsed-seconds
prefixes; the path is printed in the TUI on exit.

## Local state and background runs

- `<cache>/chipacabra/last-check.json` — the snapshot of the latest check (updates,
  leftovers, error strings, unmanaged apps). Written by `check`, `upgrade`, `auto`, the
  TUI and the GUI.
- `<cache>/chipacabra/trust.json` — bounded publisher/evidence baseline for
  direct-download updates (signer identity, evidence flags, verified version).
- `<cache>/chipacabra/history.json` — bounded operation history, read by `cpc history`
  and loaded into the GUI activity list on start.
- `<cache>/chipacabra/logs/` — per-run operation logs.
- `<cache>/chipacabra/quarantine/<op-id>/` — files removed by cleanups/uninstalls and
  `.reg` exports of deleted registry values, with `manifest.json`. Items older than 7
  days or beyond 512 MB are pruned automatically. `cpc undo` restores the latest
  operation (or one by id); `cpc leftovers` shows why each item was detected, its
  approximate size and risk (`safe`, `review`, `risky`).
- Scheduled runs: `cpc schedule enable --at 03:30 --mode notify` (default) only checks
  and sends a native notification when updates exist. `--mode auto` additionally
  installs updates whose profile rule has `auto = true`, verifying signatures/SHA as
  usual; failed items are recorded in history and the log, and the rest continue. On
  Linux the job is a systemd user timer and notifications use `notify-send` when
  available.

## GitHub authentication

`cpc auth login` starts GitHub Device Flow with the built-in chipacabra OAuth App
(`CHIPACABRA_GITHUB_CLIENT_ID` can override the public client id for development),
prints the one-time code, opens the browser and waits for approval. `printf %s "$TOKEN" | cpc auth login
--token-stdin` validates a classic or fine-grained personal access token instead.
Tokens are stored in the macOS Keychain or Windows Credential Manager; on other
systems, including Linux, they are written to `<cache>/chipacabra/github-token` with
mode `0600`. `GITHUB_TOKEN` and `GH_TOKEN` still
work as environment fallbacks. The token is used for search, releases and later
Gist sync, and is never written to `apps.toml`, logs or diagnostics.
`cpc auth status` shows the login, token source, remaining API quota and reset
time; `cpc auth logout` removes the stored token. See [development](development.md#github-oauth-app)
for registering an OAuth App for Device Flow.

## `learn`

`cpc learn "Krita"` searches GitHub (`in:name,description`, most stars first). For
CamelCase names such as `AmneziaVPN` it also tries split-word and name-only queries, and
scores candidates by normalized name, CamelCase tokens, repository owner against the
publisher, executable metadata and description. It picks an automatic match only when the
score is at least 55 and leads the runner-up by at least 20. Otherwise it prints up to
five candidates with stars, language, description and last push date, and asks for a
GitHub URL or `owner/repo`.

`cpc learn "Krita" KDE/krita --asset=-setup.exe` and
`cpc learn "AmneziaVPN" https://github.com/amnezia-vpn/amnezia-client/` write the rule.
`--asset` is saved per current platform in the `assets` map.
directly; trailing slashes, `.git`, release URLs and `github.com/...` links are accepted.
Learning an existing rule merges into it: an omitted `--asset` or `--silent-args` keeps
the old value, while `pin` and `sha256` are always preserved. The profile is saved to the
path given by `--profile` (default `apps.toml`).

## Cache and logs

- Windows: `%LOCALAPPDATA%\chipacabra\`
- macOS: `~/Library/Caches/chipacabra/`
- Linux: `$XDG_CACHE_HOME/chipacabra/` or `~/.cache/chipacabra/`

Inside it: `logs/` for operation logs, `github/` for ETag-cached GitHub API responses,
`appstore/` for iTunes lookup responses, `sparkle/` for cached appcasts and
`profile-sync/` for the last merged profile snapshots. A cache miss or a failed write
only costs a request.

## Examples

```sh
cpc scan --json | jq '.[] | select(.name | test("krita"; "i"))'
cpc check
cpc upgrade --id KDE/krita
cpc --profile ~/dotfiles/apps.toml tui
```
