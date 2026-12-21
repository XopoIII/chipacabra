# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.9.2

Trilingual desktop GUI, Touch ID for administrator prompts, and reliable Mac App Store,
Sparkle and cleanup operations.

### Highlights

- Added English, Russian and Simplified Chinese interface localization with system
  detection, a persisted Settings selector and localized backend messages.
- Added macOS Touch ID support for administrator prompts, configurable once in Settings;
  the password prompt remains as a fallback.
- Batched selected Mac App Store updates under one password/Touch ID prompt and made
  package capture track the newest `.pkg` and its short-lived receipt.
- Raised the Sparkle download limit so large archives such as Keka update normally.
- Failed updates now stay visible with a summary of each error and Retry failed / Open
  Activity actions; false blocker prompts and root-owned cleanup errors are fixed.
- The Inspector starts on the overview and no longer auto-selects the first row when
  switching tabs.

### Important

- Binary builds are not attached to the release; build from source with `cargo build` and
  `tauri build`.
