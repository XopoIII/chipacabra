# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)

## chipacabra v0.5.0

Diagnostics, GitHub source discovery, browser sign-in, and profile sync between machines.

### Diagnostics and source discovery

- The footer **doctor** badge is now interactive: click to open a panel with every
  environment check, its details and **Check again**. Provider errors are shown
  individually.
- **No update source** rows explain why an app has no source via a `?` help button.
- Smarter GitHub search splits CamelCase names into words, tries multiple queries and
  scores repository owners against publishers; `AmneziaVPN` now finds
  `amnezia-vpn/amnezia-client`.
- **Find source** opens a repository picker with candidate details (description, stars,
  language, last push, archived/fork), a manual GitHub URL or `owner/repo` input, and a
  preview of the latest release and compatible installer before saving.
- `cpc learn` accepts GitHub URLs, including `.git` and release page links; ambiguous
  matches print richer candidates.

### GitHub sign-in and API limits

- **Sign in with GitHub** uses OAuth Device Flow with the built-in chipacabra OAuth App:
  the browser opens automatically with a one-time code. A personal access token remains
  available as a fallback.
- Tokens are stored in macOS Keychain or Windows Credential Manager; `GITHUB_TOKEN` and
  `GH_TOKEN` stay as environment fallbacks. Secrets never enter profiles, logs,
  diagnostics or sync files.
- New **Settings** dialog with GitHub account status, API quota, sign-in/out and token
  entry.
- Unified GitHub client reports authentication and rate-limit errors with reset times;
  `cpc auth login|status|logout` and `cpc doctor` use the same account.

### Profile sync and platform assets

- Private **GitHub Gist** sync: **Sync across machines** in Settings can enable, link,
  run **Sync now** and disconnect. GUI, CLI and TUI pull before checks and push after
  `learn`/skip; conflicts are reported without overwriting either profile.
- New `assets` profile field stores per-platform/per-architecture asset patterns
  (`macos-aarch64`, `windows-x86_64`, ...); legacy `asset` stays compatible. GitHub
  releases prefer the current CPU architecture.
- `cpc sync` supports `--gist` and `--id <gist-id-or-url>` alongside `--remote`.
- Settings layout polished: aligned controls, structured sections and compact error
  boxes.

### Documentation and release process

- New trilingual `CHANGELOG.md` / `CHANGELOG.ru.md` / `CHANGELOG.zh.md` from the first
  public version, and trilingual release notes.
- Pre-commit hooks now run the same checks as CI; local documentation and tooling
  updates included.

### Important

- Binary builds are not attached to the release; build from source with `cargo build`
  and `tauri build`.
- OAuth sign-in uses the public chipacabra GitHub OAuth App; no client secret is stored
  or required for Device Flow.

See the full history in [CHANGELOG.md](CHANGELOG.md).
