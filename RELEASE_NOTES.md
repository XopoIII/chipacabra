# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.10.0

Live install progress, cancellable update batches, batch uninstall, a resilient elevated
helper and more reliable winget and pip upgrades.

### Highlights

- Live install progress shows download bytes, total size and speed, winget phases, retry
  notices and an elapsed timer. Successful items leave the update list immediately, while
  failures stay visible with compact first-line errors and full details in Activity.
- Hovering the disabled Update button reveals a Stop button that cancels the current
  process tree and stops the remaining items; completed updates stay applied.
- Batch uninstall from the Updates tab, Apps tab and WSL2 distributions with one preview,
  progress, per-item results and isolated retry; host uninstalls share one UAC prompt.
- The elevated helper owns the operation log, history, active-operation journal and
  heartbeat: closing the GUI keeps the batch running and restarting reattaches to live
  progress or records an interruption marker.
- Settings lists the profile Gists on GitHub so a Gist from another machine can be selected
  and linked, and the GitHub device code has a copy button.
- Winget transient network errors retry up to three times; PowerShell MSI to MSIX upgrades
  uninstall the old version first, stale entries attempt a direct install and running app
  blockers are closed before one retry. pip self-upgrades retry through `python -m pip`
  and pass `--break-system-packages` with an old-pip fallback.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
