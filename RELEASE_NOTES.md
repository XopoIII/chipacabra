# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.17.2

Localized screenshot and TUI polish release.

### Highlights

- Fresh high-DPI screenshots for English, Russian and Simplified Chinese
  (`docs/screenshots/{en,ru,zh}/`) covering both the desktop GUI (Updates in One Dark
  and One Light, WSL2, Cleanup, Apps) and the interactive `cpc tui` (Updates in One Dark
  and One Light, Cleanup, Apps).
- New reproducible screenshot pipeline (`scripts/gen-screenshots.mjs`) that renders the
  real SolidJS GUI and real `ratatui` frames with native `.app` icons.
- README screenshot showcase rewritten in all three languages with theme-aware GUI and
  TUI heroes plus a collapsible gallery.
- TUI Navigation Rail widened from 22 to 24 columns so cleanable-size badges
  (`610.0 MiB`) are no longer truncated in wide layouts.

### Important

- The macOS app is ad-hoc signed only and the Windows installer is not code-signed or
  notarized, so Gatekeeper and SmartScreen may warn. Nothing is automatically updated by
  the installer.
