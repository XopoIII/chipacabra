# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.17.1

A TUI reliability release fixing input, filtering and uninstall feedback.

### Highlights

- `u` never uninstalls: use `x` in Updates or Apps to uninstall selected (or highlighted)
  applications through the preview modal. The Updates action bar now shows `[x] Uninstall`.
- Uninstall operations show a dedicated progress card, and failed removals appear in the
  session log and alert banner.
- Mouse support is more dependable: capture errors are surfaced, pending terminal events
  are drained each tick, narrow-header Doctor/Settings buttons are clickable, hitboxes
  account for wide Unicode characters, modal lists scroll with the wheel, clicking outside
  a non-destructive modal closes it, and modal scrolling works on short terminals.
- Filters and selection are consistent: `a` includes WSL updates, hidden selections are
  dropped, search covers all displayed fields and localized labels, app kinds are properly
  localized, stale provider filters reset, and counters agree.
- `n` opens details in every section, help is localized in English, Russian and Chinese,
  and Windows system language is detected from the OS locale.

### Important

- The macOS app is ad-hoc signed only and the Windows installer is not code-signed or
  notarized, so Gatekeeper and SmartScreen may warn. Nothing is automatically updated by
  the installer.
