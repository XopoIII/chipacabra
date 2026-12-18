# CLI and TUI

English · [Russian](ru/cli.md) · [Chinese](zh/cli.md)

The `cpc` binary comes from the `chipacabra-cli` crate. It is a thin frontend over
`chipacabra-core`: scanning, checking and installing work the same way as in the TUI and
the GUI.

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
| `cpc scan [--json]` | Lists installed applications. The table is tab-separated: name, version, source, detail. `--json` prints the full inventory JSON. |
| `cpc check` | Runs every configured provider and prints offered updates and cleanup leftovers. Exits non-zero when a provider failed. |
| `cpc upgrade --id <package>` | Runs `check`, then installs the update whose package id matches. |
| `cpc upgrade --all` | Runs `check`, then installs every offered update one by one. |
| `cpc tui` | Opens the interactive terminal UI. |
| `cpc sync --remote <path>` | Three-way merges the local profile with a shared copy in a synced folder (or `CHIPACABRA_SYNC_PATH`). |
| `cpc learn <name> [owner/repo]` | Adds or updates a GitHub rule in the profile. Without a repository, searches GitHub and picks a confident match. |

### Options

- `cpc learn` also accepts `--asset <substring>` (asset name filter) and
  `--silent-args <args>` (arguments for a silent install).
- `cpc upgrade` requires either `--id` or `--all`.

## Output of `check`

One line per update, tab-separated:

```text
7-Zip	24.09 -> 26.02	7zip.7zip	[winget]
ripgrep	14.1.0 -> 14.1.1	BurntSushi/ripgrep	[github]
curl	8.5.0-1 -> 8.5.0-2	curl	[wsl:Ubuntu]
```

- The provider column is `[provider]`, or `[wsl:<distro>]` for packages inside a WSL2
  distribution.
- Leftovers found during the same scan are printed as
  `leftover<TAB>name<TAB>kind<TAB>detail`, where `kind` is `app` (an orphaned uninstall
  entry), `shortcut` (a broken `.lnk`), `wsl-config` (apt residual configuration) or
  `wsl-orphan` (an orphaned WSL dependency).
- Provider errors go to standard error as `error: ...`; a failed rule does not hide the
  updates other rules found. If any provider failed, `check` exits non-zero.
- When nothing is available, `check` prints `everything is up to date`.

`upgrade` prints `upgrading <name> (<package>)`, then `done: <package>` or
`failed: <name> (<package>): <error>` per item, and `log: <path>` when a log file was
created.

## TUI

`cpc tui` runs checks and installs on worker threads and reports progress over a channel.
The event loop polls keys every 100 ms.

| Key | Action |
| --- | --- |
| `Up`/`Down` or `k`/`j` | Move the cursor. |
| `PageUp`/`PageDown` | Move by 10 rows. |
| `Home`/`End` or `g`/`G` | Jump to the first/last row. |
| `Space` | Toggle selection of the current row. |
| `a` | Toggle selection of all visible rows. |
| `/` | Start editing the filter; `Enter` applies it, `Esc` clears it. |
| `Esc` (not editing) | Clear the filter. |
| `r` | Refresh checks. |
| `u` or `Enter` | Install the selected updates. |
| `q` | Quit; waits for a running install to finish. |
| `Ctrl-C` | Quit. |

The footer shows the current progress and status. Every install session writes an
operation log to `<cache>/chipacabra/logs/operations-<timestamp>-<pid>.log` with
elapsed-seconds prefixes; the path is printed in the TUI on exit.

## `learn`

`cpc learn "Krita"` searches GitHub (`in:name,description`, most stars first), scores
candidates by normalized name, executable metadata, publisher and description, and picks
an automatic match only when the score is at least 55 and leads the runner-up by at least
20. Otherwise it prints up to five candidates and asks for `owner/repo`.

`cpc learn "Krita" KDE/krita --asset=-setup.exe` writes the rule directly. Learning an
existing rule merges into it: an omitted `--asset` or `--silent-args` keeps the old
value, while `pin` and `sha256` are always preserved. The profile is saved to the path
given by `--profile` (default `apps.toml`).

## Cache and logs

- Windows: `%LOCALAPPDATA%\chipacabra\`
- macOS: `~/Library/Caches/chipacabra/`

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
