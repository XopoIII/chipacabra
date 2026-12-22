# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.16.2

A shared application layer and a full terminal toolkit for console workflows.

### Highlights

- Added `chipacabra-app` with shared use cases for checks, installs, cleanup,
  maintenance, uninstall, diagnostics, GitHub auth, Gist sync and scheduling; CLI, TUI
  and GUI now share orchestration, events, cancellation and DTOs.
- New CLI commands `cpc clean`, `cpc maintenance`, `cpc uninstall`, `cpc quarantine` and
  `cpc doctor --fix` with plan previews, `--dry-run`, `--yes` and `--json`; destructive
  commands require `--yes` without a TTY.
- `cpc tui` expanded to Updates, Apps, Cleanup, Maintenance, Activity and Doctor sections
  with confirmations, cancellation, uninstall, source search with package managers and
  optional assets, leftovers cleanup/undo and safe doctor fixes.
- GUI cleanup, maintenance, doctor fixes, GitHub auth, Gist sync, source search and
  single uninstall now use the shared services.

### Important

- The macOS app is ad-hoc signed only and the Windows installer is not code-signed or
  notarized, so Gatekeeper and SmartScreen may warn. Nothing is automatically updated by
  the installer.
