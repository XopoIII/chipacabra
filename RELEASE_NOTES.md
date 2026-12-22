# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.11.0

Source cleanup with live progress and stop control, safer version ordering, and more
reliable gem, pip and Cargo updates.

### Highlights

- The Cleanup tab now offers cache and old-install cleanup for active sources: Homebrew,
  npm, pip, Cargo, RubyGems, App Store, GitHub and old chipacabra logs, with previews,
  sizes and confirmations. Cleanup actions and batch leftover deletion run with live footer
  progress and a Stop button that keeps partial results.
- Leftovers are listed above source cleanup and support Delete all for the whole list and
  each group; loading placeholders appear while cleanup options are fetched.
- Version ordering handles mixed alphanumeric pre-releases, fixing false downgrade offers
  for beta apps such as Tunnelblick. Sparkle picks appcast items by build version, fixing
  false updates such as Ghostty's old malformed entry.
- Cargo updates keep installed features (`--features cli`), allow 60 minutes for heavy
  builds and verify the installed version. gem prefers Homebrew Ruby, handles protected
  gem directories via user install or admin authorisation, detects `RubyGems` errors that
  exit with status 0 and verifies results. pip self-updates handle Homebrew-managed pip and
  stale metadata.
- The footer progress bar wraps under the status text on narrow windows instead of covering
  download speed, and Touch ID setup guides Full Disk Access when macOS requires it.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
