# Security and trust

English · [Russian](ru/security.md) · [Chinese](zh/security.md)

chipacabra runs installers, which makes it equivalent in power to a downloader. Its core
promise is that any installer it downloads must be verified before execution, and that
anything it cannot verify is refused with a reason. The repository's [`SECURITY.md`](../SECURITY.md)
is the concise policy; this page explains how it is enforced.

## Installer verification

1. **SHA-256** — when a checksum is known (the profile's `sha256` field or the digest
   GitHub publishes for a release asset), the downloaded bytes must match it. A
   `sha256:` prefix is accepted.
2. **Platform signature** — after the hash check:
   - **Windows**: Authenticode through `WinVerifyTrust` using the offline cached trust
     state and no UI. Unsigned, invalid or untrusted files are refused.
   - **macOS `.pkg`**: `pkgutil --check-signature` and `spctl --assess --type install`.
   - **macOS bundles and executables**: `codesign --verify --deep --strict` and
     `spctl --assess --type execute`. Both are required because `codesign` alone accepts
     ad-hoc and self-signed signatures.
   - **Sparkle**: the downloaded archive's EdDSA signature is verified against the
     app's `SUPublicEDKey` before installation.
   - **Linux GitHub assets**: a checksum (`sha256` in the rule or the GitHub asset digest)
     is mandatory, both on a Linux host and inside WSL distributions; generic Linux has
     no platform signature check here, so the checksum is the trust anchor. Distribution
     packages are trusted through their repository signatures.
3. **Refusal** - an unverifiable download is deleted and not run. On platforms without
   signature verification (Linux hosts), direct installer execution is refused and only
   the checksum-gated Linux asset installer runs.

### Publisher continuity

Verification also extracts a stable publisher identity: macOS uses the code-signing
`TeamIdentifier` (or `Developer ID Installer` team for `.pkg`), and Windows uses the
normalized certificate subject. Before installing an update, chipacabra compares it
with the signer of the currently installed application and with the local trust ledger
`<cache>/chipacabra/trust.json`. A different publisher is refused, and the ledger also
refuses an update whose cryptographic evidence (SHA-256, platform signature or Sparkle
EdDSA) is weaker than the previous verified release. Certificate renewal with the same
publisher subject is accepted and recorded with the new thumbprint.

These continuity checks apply to installers chipacabra downloads itself (GitHub
Releases, Roblox, Sparkle, WSL hash-only installs are not publisher-checked). A manual
`cpc upgrade` can confirm an intended change with `--allow-publisher-change` or
`--allow-weaker-evidence`; automatic runs never accept these overrides. The ledger is
written atomically with `0600` permissions where supported and contains no secrets.

The CLI update manifest (`chipacabra-release.json`) is verified with the embedded Minisign
public key over the exact manifest bytes; only release download URLs under the project's
GitHub Releases prefix are accepted, and the selected archive must match the signed SHA-256
and size before extraction and a `--version` smoke test. It covers the `cpc` binaries for
Windows, macOS and Linux and desktop archive entries used by the Linux desktop app. The
desktop app uses the same signing key through the Tauri updater plugin on Windows and macOS
and verifies each updater artifact's signature; the desktop app can also update an installed
`cpc` binary at its explicit path after the same manifest, checksum and smoke-test checks.

Operating-system updates are executed by the platform's own update mechanism rather than
downloaded by chipacabra: Windows Update Agent for Windows updates and drivers,
`softwareupdate` for macOS, distribution repositories for `apt`/`dnf`/`pacman`/`zypper`,
and `fwupd` for firmware. Trust in those packages comes from the operating system's
signature policy. chipacabra only orchestrates elevation and never runs as root.

Downloaded installers live in a unique temporary directory that is removed on drop,
whether verification or installation succeeds or fails. macOS `.zip`/`.dmg` installs keep
the old bundle until the replacement copy succeeds and restore it on failure.

## Uninstall safety

- The install directory is removed only when it is strictly inside a known install root
  (`Program Files`, `LocalAppData\Programs`, `/Applications`); the root itself and paths
  elsewhere are never deleted.
- Leftovers outside those rules are reported in `kept_paths` instead of being removed.
- Temporary and shortcut cleanup matches names derived from the application name;
  prefix matches require at least four characters.
- A failed uninstaller stops before any cleanup.
- On Linux, applications are removed through the owning package manager, Flatpak or
  Snap; user-local desktop entries and binaries under `~/.local` are quarantined.
  Privileged commands run one at a time through `sudo` or `pkexec`.
- Leftover and uninstall cleanup moves items into quarantine; if quarantining fails,
  or a registry key cannot be exported for undo, the item is kept and reported instead
  of being permanently deleted.
- Orphaned application-data folders containing user documents, databases, keys or
  nested executables are marked `risky`; mass cleanup never selects them and an
  explicit per-item confirmation is required. Symlinks and reparse points are not
  scanned or removed as orphan folders, and the risk assessment is repeated right
  before deletion.
## Profiles are executable input

`apps.toml` is machine-local state and is git-ignored. A profile pulled from someone
else's repository can point at arbitrary GitHub repositories, assets, silent arguments
and hashes, so treat it like code: review it before using it. The profile never contains
credentials.

## Secrets and network

- GitHub credentials are stored in the macOS Keychain or Windows Credential Manager via
  `cpc auth login` / the GUI Settings panel; on Linux they are written to
  `<cache>/chipacabra/github-token` with mode `0600`. `GITHUB_TOKEN` and `GH_TOKEN` remain
  environment fallbacks. The token is never written to `apps.toml`, logs, diagnostics or
  sync files.
- OAuth Device Flow requests the `gist read:user` scopes so the same login can sync
  profiles through a private Gist and read the account login. A PAT can be used instead
  (the `gist` scope is required for Gist sync).
- All GitHub API calls go through one client that sends the token only to GitHub and
  reports authentication and rate-limit errors without echoing the secret.
- HTTP responses are cached under `<cache>/chipacabra/` for ETag revalidation; a cache
  miss or a failed write only costs a request.
- Provider commands run with timeouts; on Linux the single `sudo -v` authorisation
  prompt is the only interactive step. No telemetry is collected and nothing is uploaded.
  If `security_advisories = true` is explicitly enabled in `[policy]`, exact package
  names and versions of outdated ecosystem packages (`npm`, `cargo`, `pip`/`pipx`, `gem`,
  `go`, including inside WSL) are sent to `https://api.osv.dev/v1/querybatch`; results are
  cached locally for 24 hours and the option is off by default. Advisory lookup failures
  are warnings and never hide updates.

## Reporting a vulnerability

Please report privately through GitHub Security Advisories:
<https://github.com/Xopoiii/chipacabra/security/advisories/new>. Do not open a public
issue for a vulnerability. There are no supported releases yet; the project is
personal-first and pre-1.0.
