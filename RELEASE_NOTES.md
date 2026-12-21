# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.8.0

Language ecosystem providers on Windows and macOS, global-only WSL2 ecosystems, scoped
GitHub rules for WSL and more reliable Windows uninstall cleanup.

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

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
