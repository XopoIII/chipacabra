//! Safe extraction of the single CLI binary from release archives.

use std::io::Read;
use std::path::Path;

use super::SelfUpdateError;
use super::manifest::MAX_ASSET_BYTES;

/// Extracts the `cpc`/`cpc.exe` binary from a `.tar.gz` or `.zip` release.
///
/// Only the expected file name at a normalized relative path is accepted;
/// symlinks, parent paths and oversized payloads are rejected.
///
/// # Errors
/// Returns [`SelfUpdateError`] when the archive format is unsupported, the
/// binary is missing, the archive is malformed or the extracted file exceeds
/// the size limit.
pub fn extract_binary(asset_name: &str, bytes: &[u8]) -> Result<Vec<u8>, SelfUpdateError> {
    extract_named(asset_name, bytes, expected_binary())
}

/// Extracts the `chipacabra-gui` binary from a Linux desktop release archive.
///
/// # Errors
/// Returns [`SelfUpdateError`] when the archive is unsupported or malformed
/// or does not contain `chipacabra-gui`.
pub fn extract_gui_binary(asset_name: &str, bytes: &[u8]) -> Result<Vec<u8>, SelfUpdateError> {
    extract_named(asset_name, bytes, "chipacabra-gui")
}

/// Extracts one expected plain file name from a `.tar.gz` or `.zip` archive.
fn extract_named(
    asset_name: &str,
    bytes: &[u8],
    expected: &'static str,
) -> Result<Vec<u8>, SelfUpdateError> {
    if has_suffix(asset_name, ".tar.gz") || has_suffix(asset_name, ".tgz") {
        extract_tar_gz(bytes, expected)
    } else if has_suffix(asset_name, ".zip") {
        extract_zip(bytes, expected)
    } else {
        Err(SelfUpdateError::Archive(format!(
            "unsupported update archive format: {asset_name}"
        )))
    }
}

/// Case-insensitive suffix check without a lowercase allocation.
fn has_suffix(name: &str, suffix: &str) -> bool {
    name.len() >= suffix.len()
        && name.as_bytes()[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix.as_bytes())
}

/// Expected binary file name for the current platform.
fn expected_binary() -> &'static str {
    if cfg!(windows) { "cpc.exe" } else { "cpc" }
}

/// Whether a path from an archive is a plain file name without traversal.
fn safe_entry_name(path: &Path, expected: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name == expected)
        && path.components().all(|component| {
            matches!(
                component,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

/// Reads a bounded regular file from a tar.gz archive.
fn extract_tar_gz(bytes: &[u8], expected: &str) -> Result<Vec<u8>, SelfUpdateError> {
    let decoder = flate2::read::GzDecoder::new(bytes);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|error| SelfUpdateError::Archive(format!("cannot read tar archive: {error}")))?;
    for entry in entries {
        let mut entry = entry
            .map_err(|error| SelfUpdateError::Archive(format!("invalid tar entry: {error}")))?;
        let path = entry
            .path()
            .map_err(|error| SelfUpdateError::Archive(format!("invalid tar path: {error}")))?
            .into_owned();
        if !safe_entry_name(&path, expected) {
            continue;
        }
        if !entry.header().entry_type().is_file() {
            return Err(SelfUpdateError::Archive(format!(
                "{} in the archive is not a regular file",
                path.display()
            )));
        }
        return read_bounded(&mut entry, MAX_ASSET_BYTES);
    }
    Err(SelfUpdateError::Archive(format!(
        "archive does not contain {expected}"
    )))
}

/// Reads a bounded regular file from a zip archive.
fn extract_zip(bytes: &[u8], expected: &str) -> Result<Vec<u8>, SelfUpdateError> {
    let reader = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|error| SelfUpdateError::Archive(format!("cannot read zip archive: {error}")))?;
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|error| SelfUpdateError::Archive(format!("invalid zip entry: {error}")))?;
        let name = file
            .name()
            .map_err(|error| SelfUpdateError::Archive(format!("invalid zip name: {error}")))?;
        let path = Path::new(name.as_ref()).to_path_buf();
        if !safe_entry_name(&path, expected) {
            continue;
        }
        if !file.is_file() {
            return Err(SelfUpdateError::Archive(format!(
                "{} in the archive is not a regular file",
                path.display()
            )));
        }
        return read_bounded(&mut file, MAX_ASSET_BYTES);
    }
    Err(SelfUpdateError::Archive(format!(
        "archive does not contain {expected}"
    )))
}

/// Reads an entry up to `limit` bytes and rejects larger content.
fn read_bounded<R: Read>(reader: &mut R, limit: u64) -> Result<Vec<u8>, SelfUpdateError> {
    let mut output = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut output)
        .map_err(|error| SelfUpdateError::Archive(format!("cannot read archive entry: {error}")))?;
    if output.len() as u64 > limit {
        return Err(SelfUpdateError::TooLarge("extracted update binary"));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{expected_binary, extract_binary, extract_gui_binary, safe_entry_name};
    use crate::self_update::SelfUpdateError;
    use std::path::Path;

    fn tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        {
            let mut builder = tar::Builder::new(&mut encoder);
            for (name, data) in entries {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                builder
                    .append_data(&mut header, name, *data)
                    .expect("tar entry");
            }
            builder.finish().expect("tar finishes");
        }
        encoder.finish().expect("gzip finishes")
    }

    #[test]
    fn rejects_parent_paths_in_archive_names() {
        assert!(safe_entry_name(Path::new("cpc"), "cpc"));
        assert!(safe_entry_name(Path::new("bin/cpc"), "cpc"));
        assert!(!safe_entry_name(Path::new("../cpc"), "cpc"));
        assert!(!safe_entry_name(Path::new("cpc.exe"), "cpc"));
    }

    #[test]
    fn extracts_tar_gz_binary_and_rejects_missing_or_unsupported() {
        let archive = tar_gz(&[("other.txt", b"x"), (expected_binary(), b"binary")]);
        assert_eq!(
            extract_binary("cpc-aarch64-apple-darwin.tar.gz", &archive).expect("extracts"),
            b"binary"
        );
        let missing = tar_gz(&[("other.txt", b"x")]);
        let error = extract_binary("cpc.tar.gz", &missing).expect_err("missing binary");
        assert!(matches!(error, SelfUpdateError::Archive(_)));
        let error = extract_binary("cpc.rpm", b"data").expect_err("unsupported format");
        assert!(matches!(error, SelfUpdateError::Archive(_)));
    }

    #[test]
    fn extracts_gui_binary_from_dot_prefixed_tar_entry() {
        let archive = tar_gz(&[
            ("./chipacabra.desktop", b"desktop"),
            ("./chipacabra-gui", b"gui-binary"),
        ]);
        assert_eq!(
            extract_gui_binary("chipacabra-gui-x86_64-unknown-linux-gnu.tar.gz", &archive)
                .expect("extracts gui"),
            b"gui-binary"
        );
        let missing = tar_gz(&[("cpc", b"cli")]);
        let error = extract_gui_binary("chipacabra-gui.tar.gz", &missing).expect_err("missing");
        assert!(matches!(error, SelfUpdateError::Archive(_)));
    }

    #[test]
    fn rejects_malformed_archives() {
        let error = extract_binary("cpc.tar.gz", b"not gzip").expect_err("bad tar");
        assert!(matches!(error, SelfUpdateError::Archive(_)));
        let error = extract_binary("cpc.zip", b"not zip").expect_err("bad zip");
        assert!(matches!(error, SelfUpdateError::Archive(_)));
    }
}
