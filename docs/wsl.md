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

| Manager | Check | Update | Uninstall |
| --- | --- | --- | --- |
| `apt` | `apt-get --just-print --quiet upgrade` | `apt-get -y install --only-upgrade <package>` with noninteractive frontend and conffile flags. | `apt-get -y purge <package>`. |
| `dnf` | `dnf -q --color=never check-update` (exit code 100 means updates) plus installed versions. | `dnf -y --color=never upgrade <package>`. | `dnf -y --color=never remove <package>`. |
| `pacman` | `pacman -Qu` | Full `pacman -Syu --noconfirm`; partial Arch upgrades are unsupported, so one row upgrades the system. | `pacman -R --noconfirm <package>`. |
| `zypper` | `zypper --xmlout --non-interactive list-updates` | `zypper --non-interactive --auto-agree-with-licenses update <package>`. | `zypper --non-interactive remove <package>`. |

Check queries time out after 180 seconds; one update times out after 15 minutes.

## Uninstall and leftovers

WSL packages have an uninstall action in the GUI just like host applications. The
preview shows the exact command that will run inside the distribution; no administrator
prompt is needed on Windows because commands run as root inside WSL.

Residual packages are listed in the **Leftovers** section next to Windows orphans:

- **apt residual config** (`dpkg-query` state `config-files`, shown as `WSL config`):
  configuration files left after a package was removed; cleanup runs
  `apt-get -y purge <package>`.
- **apt orphaned packages** (`apt-get --just-print autoremove`, shown as `WSL orphan`):
  automatically installed dependencies no installed package needs anymore; cleanup
  purges the package.
- **pacman orphans** (`pacman -Qtdq`, shown as `WSL orphan`): cleanup runs
  `pacman -Rns --noconfirm <package>`.
- dnf (`repoquery --unneeded`) and zypper (`packages --unneeded`) are checked best-effort
  when the command is available; otherwise no leftovers are reported for that manager.

WSL leftovers use `wsl:<distro>:<manager>:<kind>:<package>` ids and the CLI prints them
as `leftover` lines with kind `wsl-config` or `wsl-orphan`.

## Errors and display

- A failing distribution or manager is recorded as a provider error; other
  distributions and managers still run and their updates are kept.
- Package names are validated before being passed as a single non-option argument.
- In `cpc check` and the TUI, WSL updates use the provider label `wsl:<distro>`.
- In the GUI they appear in a separate, collapsed-by-default section per distribution
  with their own update action (`Update all in <distro>` or `Update N in <distro>`).
  The main **Update** button, **Select all** and search filter treat them separately
  from host applications.
- WSL packages can be uninstalled from the GUI; the package is removed through its
  package manager inside the distribution.
- WSL support is Windows-only; on other platforms the provider is inert.
