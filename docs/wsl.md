# WSL2 updates

English · [Russian](ru/wsl.md) · [Chinese](zh/wsl.md)

On Windows the `wsl` provider checks packages inside every registered WSL2 distribution.
No profile rules are needed: distributions and package managers are discovered
automatically.

## Discovery

- WSL2 distributions are read from the current user's registry key
  `Software\Microsoft\Windows\CurrentVersion\Lxss`; only entries with `Version = 2` are
  included, sorted by name.
- Inside each distribution a probe runs `command -v` for `apt-get`, `dnf`, `pacman` and
  `zypper`. Every installed manager is checked in a stable order.

## Commands

All commands run through `wsl.exe` as root, non-interactively, with `LC_ALL=C`:

```text
wsl.exe -u root -d <distro> --exec env ...
```

| Manager | Check | Update |
| --- | --- | --- |
| `apt` | `apt-get --just-print --quiet upgrade` | `apt-get -y install --only-upgrade <package>` with noninteractive frontend and conffile flags. |
| `dnf` | `dnf -q --color=never check-update` (exit code 100 means updates) plus installed versions. | `dnf -y --color=never upgrade <package>`. |
| `pacman` | `pacman -Qu` | Full `pacman -Syu --noconfirm`; partial Arch upgrades are unsupported, so one row upgrades the system. |
| `zypper` | `zypper --xmlout --non-interactive list-updates` | `zypper --non-interactive --auto-agree-with-licenses update <package>`. |

Check queries time out after 180 seconds; one update times out after 15 minutes.

## Errors and display

- A failing distribution or manager is recorded as a provider error; other
  distributions and managers still run and their updates are kept.
- Package names are validated before being passed as a single non-option argument.
- In `cpc check` and the TUI, WSL updates use the provider label `wsl:<distro>`.
- In the GUI they appear in a separate, collapsed-by-default section per distribution
  with their own update action (`Update all in <distro>` or `Update N in <distro>`).
  The main **Update** button, **Select all** and search filter treat them separately
  from host applications.
- WSL packages cannot be uninstalled from the GUI. Use the distribution's package
  manager for that.
- WSL support is Windows-only; on other platforms the provider is inert.
