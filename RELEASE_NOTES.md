# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.14.0

Refined Apps accordions and filters, broader Windows cleanup, and more reliable WSL and
ecosystem updates.

### Highlights

- The Apps tab now filters by **All / Up to date / WSL2 / No source**, and the toolbar
  provider filter includes **WSL2** and **No source**. **WSL2** and **No source** are
  collapsible accordions docked above the action bar with always-visible headers and
  full-width rows matching host applications; WSL2 rows show their distribution directly.
- Cleanup now covers Windows browser profile caches, Zed/VS Code/TabNine caches, crash
  dumps and logs, the npm and GUI webview caches, and Windows Update, Delivery
  Optimization and error-report caches with one administrator prompt. WSL2 cleanup adds
  nvm download cache, uv cache, pnpm store and goimports cache actions.
- Inline cleanup confirmations keep the confirm button in place while the cancel cross
  appears in a reserved slot to its left.
- nvm updates remove the superseded Node version after migrating global packages, fixing
  repeated Node.js update offers; WSL2 nvm uninstall switches away from active versions,
  WSL2 pip updates retry with `--ignore-installed`, and Go tools install using the path
  recorded by `go version -m`.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
