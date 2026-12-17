//! Executable metadata from the PE version resource.
//!
//! The primary reader is `pelite`, a pure-Rust PE parser: no `unsafe` in our
//! code, and it compiles and runs on every platform. Windows' own
//! `GetFileVersionInfo` API is the fallback for images the parser cannot read
//! (packed or malformed executables), see [`version_winapi`].

use std::path::Path;

use pelite::FileMap;
use pelite::image::VS_VERSION;
use pelite::resources::Resources;
use pelite::{pe32, pe64};

use crate::model::ExeMeta;
use crate::scan::normalize::non_empty;

/// Reads version metadata from the executable at `path`.
///
/// Returns `None` when the file cannot be opened or has no version resource.
pub(super) fn read_exe_meta(path: &Path) -> Option<ExeMeta> {
    read_with_pelite(path).or_else(|| super::version_winapi::read_exe_meta(path))
}

/// Reads the version resource with the pure-Rust parser.
fn read_with_pelite(path: &Path) -> Option<ExeMeta> {
    use pe64::Pe as _;

    let map = FileMap::open(path).ok()?;
    match pe64::PeFile::from_bytes(&map) {
        Ok(file) => from_resources(file.resources().ok()?),
        Err(pelite::Error::PeMagic) => {
            use pe32::Pe as _;

            let file = pe32::PeFile::from_bytes(&map).ok()?;
            from_resources(file.resources().ok()?)
        }
        Err(_) => None,
    }
}

/// Extracts the interesting fields of a version resource.
///
/// The string table wins over the binary fixed info: installers keep the
/// strings up to date while `VS_FIXEDFILEINFO` is often stale (Windows system
/// binaries still carry `6.2` as their file version for compatibility).
fn from_resources(resources: Resources<'_>) -> Option<ExeMeta> {
    let info = resources.version_info().ok()?;
    let fixed = info.fixed();
    let language = info.translation().first().copied().unwrap_or_default();
    let string = |key: &str| {
        info.value(language, key)
            .and_then(|value| non_empty(&value))
    };

    Some(ExeMeta {
        product_name: string("ProductName"),
        company_name: string("CompanyName"),
        file_description: string("FileDescription"),
        file_version: string("FileVersion")
            .or_else(|| fixed.and_then(|f| version_string(f.dwFileVersion))),
        product_version: string("ProductVersion")
            .or_else(|| fixed.and_then(|f| version_string(f.dwProductVersion))),
    })
}

/// The version as `a.b.c.d`, dropping the all-zero value.
fn version_string(version: VS_VERSION) -> Option<String> {
    let text = version.to_string();
    (text != "0.0.0.0").then_some(text)
}

#[cfg(test)]
mod tests {
    use pelite::image::VS_VERSION;

    use super::version_string;

    #[test]
    fn formats_versions() {
        let version = VS_VERSION {
            Major: 1,
            Minor: 2,
            Patch: 3,
            Build: 4,
        };
        assert_eq!(version_string(version), Some("1.2.3.4".to_owned()));
    }

    #[test]
    fn drops_the_zero_version() {
        let zero = VS_VERSION {
            Major: 0,
            Minor: 0,
            Patch: 0,
            Build: 0,
        };
        assert_eq!(version_string(zero), None);
    }

    /// Both readers must extract version metadata from a real executable.
    ///
    /// Exact equality is not asserted: system binaries carry several stale
    /// version blocks, and the Win32 API and the parser may pick different
    /// ones. What matters is that both paths work and agree on the publisher.
    #[test]
    fn both_readers_read_a_system_executable() {
        let path = std::path::Path::new(r"C:\Windows\System32\notepad.exe");
        if !path.is_file() {
            return;
        }
        let parsed = super::read_with_pelite(path);
        let fallback = super::super::version_winapi::read_exe_meta(path);
        for (reader, meta) in [("pelite", parsed), ("WinAPI", fallback)] {
            let meta = meta.unwrap_or_else(|| panic!("{reader} should read notepad.exe"));
            assert!(
                meta.file_version.is_some(),
                "{reader} should find a version"
            );
            assert_eq!(
                meta.company_name.as_deref(),
                Some("Microsoft Corporation"),
                "{reader} should find the publisher"
            );
        }
    }
}
