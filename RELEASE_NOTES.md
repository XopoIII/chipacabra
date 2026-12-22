# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.16.1

One-command installation now delivers the full desktop app and `cpc` CLI.

### Highlights

- GitHub Releases now publish the desktop GUI alongside `cpc`: `chipacabra.app` tarballs
  for macOS Apple Silicon and Intel (ad-hoc signed) and a per-user NSIS installer for
  Windows x64. The workflow validates every project version against the tag, checks the
  macOS bundle metadata, ad-hoc signs the macOS app, and attests both CLI and GUI assets.
- `install.sh` (macOS) and `install.ps1` (Windows) now install the desktop app and `cpc`,
  verify both archives against `SHA256SUMS` before changing the system, and ask what to
  launch afterwards: the desktop app, `cpc tui`, or nothing. `CHIPACABRA_LAUNCH` chooses
  `gui`, `tui` or `none` without a prompt, `CHIPACABRA_NO_LAUNCH=1` skips it, and
  `CHIPACABRA_APP_DIR` changes the macOS app destination.
- README, FAQ, GUI and development guides in English, Russian and Chinese describe the
  new downloads, install locations and launch prompt.

### Important

- The macOS app is ad-hoc signed only and the Windows installer is not code-signed or
  notarized, so Gatekeeper and SmartScreen may warn. Nothing is automatically updated by
  the installer.
