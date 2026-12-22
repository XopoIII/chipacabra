# Release notes

English · [Russian](RELEASE_NOTES.ru.md) · [Chinese](RELEASE_NOTES.zh.md)


## chipacabra v0.16.0

Prebuilt CLI releases and one-command installers for Windows and macOS.

### Highlights

- GitHub Releases now publish `cpc` archives for Windows x64, macOS Apple Silicon and
  macOS Intel, built by `.github/workflows/release.yml`. The workflow checks that the tag
  matches the workspace version, smoke-tests the native binaries, generates `SHA256SUMS`
  and attaches GitHub build provenance attestations.
- Install the latest CLI with one command:
  `curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh`
  on macOS, or
  `irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex`
  in PowerShell on Windows. Both scripts verify the archive against `SHA256SUMS`, install
  `cpc` into a per-user directory and print next steps.
- The README, FAQ and development guide explain downloads, checksum verification,
  attestation checks and the release process in English, Russian and Chinese.

### Important

- The binaries and install scripts are not code-signed or notarized yet, so SmartScreen
  and Gatekeeper may warn. GUI installers are not included.
