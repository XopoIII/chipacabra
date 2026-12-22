# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.12.0

Broader disk cleanup, a storage usage command and safer leftover detection.

### Highlights

- Source cleanup now also removes Rust `target/` build directories, browser and editor
  caches, old temporary files and user logs. On macOS it can clear the CoreSimulator dyld
  cache and system diagnostic logs with one administrator prompt.
- The new `cpc storage` command shows the largest directories and files under a path
  (`--path`, `--limit`, `--files`, `--json`).
- Quarantine is pruned automatically on startup (7 days / 512 MB), and cleanup previews
  for age-filtered actions count only files that will really be removed.
- macOS orphan-data scanning now ignores helper bundles of installed applications and
  chipacabra's own data, so live app data is no longer offered for cleanup.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
