# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.17.3

Cleanup safety and UI responsiveness release.

### Highlights

- Apps and updates search now matches only the application name and package ID in the GUI
  and TUI; provider filtering stays in the dedicated provider filter.
- The GUI can resolve profile sync conflicts rule by rule, and WSL update actions are
  right-aligned.
- Cleanup buttons stay responsive: results appear immediately, maintenance sizes refresh
  in the background only for the affected source, and post-action checks no longer lock the
  interface.
- Maintenance actions can be expanded to inspect every exact path with its own size and
  clean each path individually with confirmation.
- macOS system log cleanup now uses the supported `/usr/bin/log erase --all` command; the
  protected CoreSimulator dyld cache entry was removed, and administrator errors are
  reported cleanly.

### Important

- The macOS app is ad-hoc signed only and the Windows installer is not code-signed or
  notarized, so Gatekeeper and SmartScreen may warn. Nothing is automatically updated by
  the installer.
