# WSL2 updates

English · [Russian](ru/wsl.md) · [Chinese](zh/wsl.md)

On Windows the `wsl` provider checks packages inside every registered WSL2 distribution.
No profile rules are needed for OS packages or language ecosystems: distributions,
package managers and ecosystem tools are discovered automatically. A GitHub Releases
rule with `distro = "<name>"` can target one distribution explicitly. On a Linux host
the same `apt`/`dnf`/`pacman`/`zypper` support runs locally through the `linux`
provider; see [Scanning, providers and verification](providers.md#linux-inventory).

## Discovery

- WSL2 distributions are read from the current user's registry key
  `Software\Microsoft\Windows\CurrentVersion\Lxss`; only entries with `Version = 2` are
  included, sorted by name.
- Inside each distribution a probe runs `command -v` for `apt-get`, `dnf`, `pacman` and
  `zypper`. Every installed manager is checked in a stable order.
- Language ecosystems run as the distribution's default user from `$HOME`, with common
  user paths (`~/.local/bin`, `~/.cargo/bin`, `~/go/bin`, `/usr/local/go/bin`,
  `~/.npm-global/bin`) prepended to `PATH`. Windows interop binaries under `/mnt` and
  project-local `node_modules` entries are ignored, project environment overrides
  (`VIRTUAL_ENV`, `PYTHONPATH`, bundler variables, `GOWORK`) are removed, and `pip` only
  uses a global base Python interpreter (virtual environments are skipped). The supported
  ecosystems are global `npm` packages (the system npm plus every nvm-managed Node
  version), `nvm` Node versions, `cargo install` binaries, global `pip` distributions,
  `pipx` environments, Ruby gems and Go tools installed with `go install`.
- Project checkouts and their local dependencies are never inspected or updated; git
  repositories and virtual environments inside projects are left to their developer.

## Commands

OS package managers run through `wsl.exe` as root, non-interactively, with `LC_ALL=C`:

```text
wsl.exe -u root -d <distro> --exec env ...
```

| Manager | Check | Update | Uninstall |
| --- | --- | --- | --- |
| `apt` | `apt-get --just-print --quiet upgrade` | `apt-get -y install --only-upgrade <package>` with noninteractive frontend and conffile flags. | `apt-get -y purge <package>`. |
| `dnf` | `dnf -q --color=never check-update` (exit code 100 means updates) plus installed versions. | `dnf -y --color=never upgrade <package>`. | `dnf -y --color=never remove <package>`. |
| `pacman` | `pacman -Qu` | Full `pacman -Syu --noconfirm`; partial Arch upgrades are unsupported, so one row upgrades the system. | `pacman -R --noconfirm <package>`. |
| `zypper` | `zypper --xmlout --non-interactive list-updates` | `zypper --non-interactive --auto-agree-with-licenses update <package>`. | `zypper --non-interactive remove <package>`. |

Ecosystem commands run as the default user through `sh` (bash for nvm) with
`LC_ALL=C`:

```text
wsl.exe -d <distro> --exec env LC_ALL=C sh -c <script>
```

| Manager | Check | Update | Uninstall |
| --- | --- | --- | --- |
| `npm` | `npm outdated -g --depth=0 --json` for the system npm and for every nvm-managed Node version. | `npm install -g <package>@<offered version>` (pins the compatible version reported by the check). | `npm uninstall -g <package>`. |
| `nvm` | Node version directories under `$NVM_DIR/versions/node`; compares each installed version with the newest LTS release from `nodejs.org/dist/index.json`. | `nvm install --reinstall-packages-from=<old> <new>`, and switches `nvm alias default` when it pointed to the old version. | `nvm uninstall <version>`; when the version is currently active, chipacabra switches to another installed version (or deactivates nvm) and updates the default alias first. |
| `cargo` | Reads `$CARGO_HOME/.crates2.json` or `.crates.toml`; registry installs are compared with `crates.io`. Git sources are listed as installed but not checked automatically. | `cargo install --force <crate>` (or `--git <url>` for a git source). | `cargo uninstall <crate>`. |
| `pip` | `python -m pip list --outdated --format=json` using a global base Python interpreter; virtual environments and packages installed by the distribution package manager under `/usr/lib` are skipped. | `python -m pip install --upgrade <distribution>`. | `python -m pip uninstall -y <distribution>`. |
| `pipx` | `pipx list --json`; each main package is compared with its version on `pypi.org`. | `pipx upgrade <environment>`. | `pipx uninstall <environment>`. |
| `gem` | `gem outdated`; installed versions come from `gem list --local`. | `gem update --no-document <gem>`. | `gem uninstall -aIx <gem>`. |
| `go` | `go version -m` for every binary in `GOBIN` and `GOPATH/bin`; latest versions come from `proxy.golang.org`. | `go install <package path>@latest` using the package path recorded in the binary metadata. | Removes the installed binary. |

Upgrades blocked by a Debian-managed Python dependency (`RECORD file not found`) are retried
with `--ignore-installed`, installing the newer dependency into `/usr/local` instead of
removing the distribution copy.

Only global installations are listed or changed. Repository checkouts, virtual
environments, project `node_modules` and other project-local dependencies are never
updated by chipacabra.

Check queries time out after 180 seconds; one update times out after 15 minutes.

Updates stream download and installation phases to the GUI. The in-distribution
cache directories (APT/DNF/Pacman/Zypper caches, npm, pip, Cargo, gem and Go caches)
are sampled while a command runs to report downloaded bytes and transfer speed.

## GitHub Releases inside WSL

A GitHub rule with `distro = "<distribution>"` targets that distribution. Its `name`
must match an installed ecosystem package discovered there (for example an npm package,
crate, Python distribution, gem, Go tool or nvm-managed Node version). Host rules without
`distro` keep working as before.

- Without an explicit `asset` / `assets` pattern, Linux assets are preferred in this
  order: `.deb`, `.rpm`, `.tar.gz`/`.tgz`/`.tar.xz`, `.zip`, `.AppImage`, `.sh`, with the
  current CPU architecture preferred. An explicit pattern may select any asset name.
- WSL installs require a matching SHA-256 from the rule's `sha256` or the asset digest
  GitHub publishes; there is no platform signature check inside a generic Linux
  distribution. The file is written to a temporary directory on Windows and removed after
  the install.
- As root inside the distribution: `.deb` is installed with `apt-get` (or `dpkg -i`),
  `.rpm` with `dnf` (or `rpm -Uvh`), archives are extracted with `tar`/`unzip` into the
  directory named by `silent_args` or `/usr/local`, `.sh` runs with `silent_args`, and
  other files are installed as executables into `/usr/local/bin/<name>`.
- GitHub-installed packages inside WSL are not removed automatically.

## Uninstall and leftovers

WSL packages have an uninstall action in the GUI just like host applications. The
preview shows the exact command that will run inside the distribution; no administrator
prompt is needed on Windows because OS manager commands run as root inside WSL, while
ecosystem commands run as the default user.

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

## Cleanup

The **Cleanup** tab includes a WSL2 source group for every registered distribution.
It probes the distribution's OS package managers and global user ecosystem tools, then
offers cache and old-install actions with command previews and approximate sizes:
APT (`apt-get clean`, `apt-get autoremove --purge`), DNF (`dnf clean all`,
`dnf autoremove`), Pacman (`pacman -Sc`), Zypper (`zypper clean --all`), plus npm
(cache, old npx packages, logs), nvm download cache, pip cache, uv cache, pnpm store,
Cargo registry/git caches, gem cleanup/cache, Go build/module caches and goimports cache.
OS manager actions run as root inside the distribution; ecosystem actions run as the
default user with project overrides removed.

## Errors and display

- A failing distribution or manager is recorded as a provider error; other
  distributions and managers still run and their updates are kept.
- Package names and Linux paths are validated before being passed to shell commands.
- In `cpc check` and the TUI, WSL updates use the provider label `wsl:<distro>`.
- In the GUI they appear in a separate, collapsed-by-default section per distribution.
  Each row shows its manager (`WSL · apt`, `WSL · npm`, ...) and variant target when
  present (for example the nvm Node version), with its own update action
  (`Update all in <distro>` or `Update N in <distro>`). The main **Update** button,
  **Select all** and search filter treat them separately from host applications.
- `pacman` rows stay locked because one row upgrades the whole distribution.
- The **Apps** tab includes a **WSL2** section per distribution with all installed OS
  and ecosystem packages. Packages with an offered update show the newer version next
  to the installed one, and any installed WSL package can be selected for batch
  uninstall through the normal preview dialog.
- WSL packages can be uninstalled from the GUI; GitHub-installed WSL packages are
  managed manually.
- WSL support is Windows-only; on other platforms the provider is inert.
