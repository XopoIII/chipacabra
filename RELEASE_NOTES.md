# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.9.1

Refreshed high-DPI screenshots of the redesigned desktop GUI, compact multilingual READMEs
and docs site link handling fixes.

### Documentation and GUI polish

- Replaced outdated screenshots with high-DPI captures of the three-pane GUI
  (`overview-dark`, `overview-light`, `wsl2`, `cleanup`, `apps`).
- Made `README.md`, `README.ru.md` and `README.zh.md` more compact with a theme-aware
  hero preview, a collapsible gallery and a table linking full details in `docs/` and the
  Starlight documentation site.
- Updated `scripts/build-docs-site.mjs` to rewrite HTML `<img src>` / `<source srcset>`
  and nested badge links during docs builds.
- Updated the GUI sidebar version label to `v0.9.1`.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
