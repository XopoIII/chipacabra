# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.9.0

A redesigned desktop GUI, a Roblox provider, automatic Ghostty updates and clearer
GitHub source previews.

### Desktop GUI redesign

- New three-pane window (960×660 default, 600×520 minimum) with a navigation rail,
  unified toolbar, bottom action bar and right-hand Inspector that slides over below
  840 px; System / Dark / Light themes.
- Modular SolidJS interface with rich Inspector details: publisher, provider/package
  ID copy, discovery source, bundle ID, install path with Reveal in file manager, raw
  versions, copyable `cpc` command and release notes with an Open release page link.
- **Apps** combines **Up to date** and **No update source** with segmented filters;
  uninstall previews now work for up-to-date and skipped apps as well as pending
  updates. Added Environment diagnostics **Fix all**, keyboard shortcuts and safer
  URL/path shell commands.
- **Cleanup** groups leftovers by kind with total reclaimable space, risk labels and
  inline delete; fixed scroll clipping for long leftover lists.
- WSL2 background checks merge skipped, up-to-date, leftover and unmanaged results and
  surface progress failures in the detailed progress dialog.

### Providers and sources

- **Roblox** provider for Windows Player and Studio: reads the installed product binary
  version, queries Roblox's LIVE client-version API, downloads the matching versioned
  installer from `setup.rbxcdn.com` and verifies Authenticode before running it.
  `winget` skips Roblox bootstrapper packages.
- **Ghostty** on macOS is recognized as a Sparkle app even though it selects its feed
  in code: when `SUPublicEDKey` is present, chipacabra uses the official stable appcast
  `https://release.files.ghostty.org/appcast.xml`. Appcast parsing also supports
  `sparkle:fullReleaseNotesLink`.
- GitHub repository previews treat a missing `/releases/latest` (HTTP 404) as a
  repository without published releases and show an actionable warning instead of an
  HTTP 404 error.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
