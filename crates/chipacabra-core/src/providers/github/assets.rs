//! Asset selection, architecture preference and checksum verification for GitHub releases.

#[cfg(not(target_os = "linux"))]
use std::path::Path;

use sha2::{Digest as _, Sha256};

use crate::providers::ProviderError;

use super::client::{Asset, Release};

/// Picks the installer asset: the rule's substring, or the most preferred one.
pub(super) fn select_asset<'a>(release: &'a Release, pattern: Option<&str>) -> Option<&'a Asset> {
    let matching = release
        .assets
        .iter()
        .filter(|asset| is_installer(&asset.name));
    match pattern {
        Some(pattern) => matching
            .filter(|asset| asset.name.contains(pattern))
            .min_by_key(|asset| (arch_preference(&asset.name), asset.name.as_str())),
        None => matching.min_by_key(|asset| {
            (
                arch_preference(&asset.name),
                preference(&asset.name),
                asset.name.as_str(),
            )
        }),
    }
}

/// Lower is better: prefer an asset matching the current CPU architecture.
pub(super) fn arch_preference(name: &str) -> u8 {
    let lowered = name.to_ascii_lowercase();
    let arm = lowered.contains("arm64") || lowered.contains("aarch64");
    let x86 = lowered.contains("x64")
        || lowered.contains("x86_64")
        || lowered.contains("amd64")
        || lowered.contains("intel");
    let universal = lowered.contains("universal");
    match crate::config::platform_arch() {
        "aarch64" => {
            if arm || universal {
                0
            } else if x86 {
                2
            } else {
                1
            }
        }
        "x86_64" => {
            if x86 || universal {
                0
            } else if arm {
                2
            } else {
                1
            }
        }
        _ => 0,
    }
}

/// Whether an asset name is something we can install on this platform.
#[cfg(target_os = "macos")]
pub(super) fn is_installer(name: &str) -> bool {
    is_dmg(name) || is_zip(name) || is_pkg(name)
}

/// Whether an asset name is something we can install on this platform.
#[cfg(target_os = "linux")]
pub(super) fn is_installer(name: &str) -> bool {
    is_linux_asset(name)
}

/// Whether an asset name is something we can install on this platform.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn is_installer(name: &str) -> bool {
    is_exe(name) || is_msi(name)
}

/// Whether the asset is a Windows executable.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn is_exe(name: &str) -> bool {
    has_extension(name, "exe")
}

/// Whether the asset is an MSI package.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn is_msi(name: &str) -> bool {
    has_extension(name, "msi")
}

/// Whether the asset is a macOS disk image.
#[cfg(target_os = "macos")]
pub(super) fn is_dmg(name: &str) -> bool {
    has_extension(name, "dmg")
}

/// Whether the asset is a ZIP archive.
#[cfg(target_os = "macos")]
pub(super) fn is_zip(name: &str) -> bool {
    has_extension(name, "zip")
}

/// Whether the asset is a macOS installer package.
#[cfg(target_os = "macos")]
pub(super) fn is_pkg(name: &str) -> bool {
    has_extension(name, "pkg")
}

/// Case-insensitive extension check.
#[cfg(not(target_os = "linux"))]
pub(super) fn has_extension(name: &str, expected: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

/// Lower is better.
#[cfg(target_os = "macos")]
pub(super) fn preference(name: &str) -> u8 {
    if is_dmg(name) {
        0
    } else if is_zip(name) {
        1
    } else if is_pkg(name) {
        2
    } else {
        9
    }
}

/// Lower is better: an MSI needs no bundled silent flags.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn preference(name: &str) -> u8 {
    u8::from(!is_msi(name))
}

/// Lower is better: package and archive assets are preferred on Linux.
#[cfg(target_os = "linux")]
pub(super) fn preference(name: &str) -> u8 {
    wsl_preference(name)
}

/// Selects an asset for an install on Linux (a Linux host or a WSL distribution).
///
/// An explicit pattern may match any asset; without one, Linux packages and
/// archives are preferred.
pub(super) fn select_wsl_asset<'a>(
    release: &'a Release,
    pattern: Option<&str>,
) -> Option<&'a Asset> {
    match pattern {
        Some(pattern) => release
            .assets
            .iter()
            .filter(|asset| asset.name.contains(pattern))
            .min_by_key(|asset| (arch_preference(&asset.name), asset.name.as_str())),
        None => release
            .assets
            .iter()
            .filter(|asset| is_linux_asset(&asset.name))
            .min_by_key(|asset| {
                (
                    arch_preference(&asset.name),
                    wsl_preference(&asset.name),
                    asset.name.as_str(),
                )
            }),
    }
}

/// Whether an asset is a Linux package or archive usable inside WSL.
pub(super) fn is_linux_asset(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "deb", "rpm", "tar.gz", "tgz", "tar.xz", "zip", "appimage", "sh",
    ]
    .iter()
    .any(|suffix| lower.strip_suffix(&format!(".{suffix}")).is_some())
}

/// Lower is better for automatic Linux asset selection.
fn wsl_preference(name: &str) -> u8 {
    let lower = name.to_ascii_lowercase();
    let suffix = |value: &str| lower.strip_suffix(value).is_some();
    if suffix(".deb") {
        0
    } else if suffix(".rpm") {
        1
    } else if suffix(".tar.gz") || suffix(".tgz") || suffix(".tar.xz") {
        2
    } else if suffix(".zip") {
        3
    } else if suffix(".appimage") {
        4
    } else if suffix(".sh") {
        5
    } else {
        9
    }
}

/// Checks a SHA-256 hash when one is known; `sha256:` prefixes are accepted.
pub(super) fn verify_sha256(bytes: &[u8], expected: Option<&str>) -> Result<(), ProviderError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let expected = expected
        .strip_prefix("sha256:")
        .unwrap_or(expected)
        .to_lowercase();
    let actual = Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut out, byte| {
            use std::fmt::Write as _;
            let _ = write!(out, "{byte:02x}");
            out
        });
    if actual == expected {
        Ok(())
    } else {
        Err(ProviderError::ChecksumMismatch { expected, actual })
    }
}
