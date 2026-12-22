# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.15.0

Better Microsoft Store version checks and honest handling of Windows components that
update themselves.

### Highlights

- Explicit `msstore` profile rules now resolve the newest compatible package version
  from the public Microsoft Store display catalog, with ETag caching and fallback to
  `winget show`. Updates install through `winget install --source msstore` because
  `winget upgrade` does not see Store catalog versions. Store apps such as Canary Mail,
  Realtek Audio Control and Intel Graphics Software are checked with real versions
  instead of `Unknown`.
- Self-updating and OS/vendor-managed Windows components (Steam content, Office
  Click-to-Run, Visual Studio Installer/SDK components, Windows Update components,
  NVIDIA/Intel/Realtek drivers and HP printer software) are classified as managed and
  shown under **Up to date** instead of **No source**.
- Vendor-only applications without an automated source (CryptoPro, Rostelecom/Gosuslugi
  plugin) remain under **No source** with specific explanations.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
