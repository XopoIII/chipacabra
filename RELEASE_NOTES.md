# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)

## chipacabra v0.5.1

Bug fixes and desktop GUI polish for update sources, skipped versions and cleanup.

### Desktop GUI

- The **Up to date** section shows managed applications with no newer version, their
  installed version and source (for example `github · owner/repo`); apps no longer
  disappear after adding a GitHub source.
- The **Skipped** section lists updates withheld by the profile and restores them one
  version at a time. **Skip** and **Restore** show inline progress and block duplicate
  clicks.
- Adding a source checks only that application and the new rule instead of rescanning
  every provider; the update list, unmanaged list and tray count update locally.
- Cleaned leftovers disappear immediately, including review-only orphaned data with an
  informational note; already removed entries are pruned instead of showing an error.
- Action buttons match the height of adjacent inputs. **Activity** starts collapsed and
  all collapsible sections share one header style.
- Icons use per-icon `lucide-solid` imports so unused icons are tree-shaken from the
  bundle.

### Update checks

- macOS bundles reporting a short version and numeric build separately (for example
  AmneziaVPN `5.1.1` + build `10`) are compared against release tags that concatenate
  them (`5.1.1.10`), avoiding false update offers.
- Profiles and the GUI keep skipped versions separately and support restoring one
  offered version.

### Important

- Binary builds are not attached to the release; build from source with `cargo build`
  and `tauri build`.
