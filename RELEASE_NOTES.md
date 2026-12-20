# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.6.0

Provider coverage, synchronization, diagnostics and TUI improvements across Windows and
macOS.

### Update providers and cleanup

- Scoop, Chocolatey and MacPorts packages are now discovered from their own manifests and
  databases, included in the managed inventory and removed through their package manager.
- Chocolatey upgrades and removals are elevated through one UAC prompt; MacPorts uses the
  administrator prompt.
- Windows review-only orphaned data in `AppData` and scheduled tasks pointing at missing
  executables are detected; `cpc orphans [--json]` lists review data separately. The
  Leftovers header shows total reclaimable space, and blocker detection uses the Windows
  Restart Manager API.

### GitHub sources and sync

- GitHub source rules save an explicit asset per current platform in `assets`; the GUI
  source dialog has an installer dropdown (automatic stays unpinned). Repository search is
  ETag-cached and candidate scoring is richer.
- The TUI lets you pick an ambiguous GitHub candidate or paste a URL/`owner/repo` manually.
- Private Gist sync handles concurrent remote edits with a bounded retry, shows the Gist
  link, last sync summary and conflicts line by line, pushes after skip changes in CLI/TUI,
  and adds a separate confirmed **Delete Gist** action. Local settings use `0600` permissions.

### Diagnostics and polish

- `doctor` checks the Windows Update drivers provider and shows the last provider error;
  token checks show the API quota reset time. Tauri login commands now match the documented
  names, and the TUI footer reports profile sync errors.
- Documentation updated in English, Russian and Chinese, including OAuth App registration
  for contributors.

### Important

- Binary builds are not attached to the release; build from source with `cargo build`
  and `tauri build`.
