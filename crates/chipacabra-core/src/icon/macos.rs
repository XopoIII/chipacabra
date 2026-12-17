//! macOS icon extraction: locate the bundle's `.icns` and convert it with `sips`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::model::InstalledApp;

/// Timeout for `sips`.
const SIPS_TIMEOUT: Duration = Duration::from_secs(10);

/// Returns a cached 64x64 PNG for the application's icon.
pub(super) fn icon_png(app: &InstalledApp) -> Option<Vec<u8>> {
    let bundle = app
        .meta
        .bundle_path
        .clone()
        .or_else(|| app.install.location.clone())?;
    let icns = locate_icns(&bundle)?;
    let key = super::cache_key("mac", &icns);
    let cache = super::cache_path(&key);
    if let Ok(bytes) = std::fs::read(&cache)
        && !bytes.is_empty()
    {
        return Some(bytes);
    }
    if let Some(parent) = cache.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    let source = icns.to_str()?;
    let target = cache.to_str()?;
    let output = crate::providers::process::run_command(
        "/usr/bin/sips",
        &["-s", "format", "png", "-Z", "64", source, "--out", target],
        SIPS_TIMEOUT,
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let bytes = std::fs::read(&cache).ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

/// Finds the bundle's main `.icns` file in `Contents/Resources`.
fn locate_icns(bundle: &Path) -> Option<PathBuf> {
    let resources = bundle.join("Contents").join("Resources");
    if !resources.is_dir() {
        return None;
    }
    let info = plist::Value::from_file(bundle.join("Contents").join("Info.plist")).ok();
    let dictionary = info.as_ref().and_then(plist::Value::as_dictionary);
    let text = |key: &str| {
        dictionary
            .and_then(|dictionary| dictionary.get(key))
            .and_then(plist::Value::as_string)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let mut candidates = Vec::new();
    if let Some(icon_file) = text("CFBundleIconFile") {
        candidates.push(with_icns_extension(&icon_file));
    }
    for key in ["CFBundleIconName", "CFBundleName"] {
        if let Some(name) = text(key) {
            candidates.push(format!("{name}.icns"));
        }
    }
    if let Some(stem) = bundle.file_stem().and_then(|stem| stem.to_str()) {
        candidates.push(format!("{stem}.icns"));
    }
    for candidate in &candidates {
        let direct = resources.join(candidate);
        if direct.is_file() {
            return Some(direct);
        }
        // APFS is usually case-insensitive, but bundle contents can come from
        // case-sensitive images too.
        if let Ok(entries) = std::fs::read_dir(&resources) {
            for entry in entries.flatten() {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(candidate)
                    && entry.path().is_file()
                {
                    return Some(entry.path());
                }
            }
        }
    }
    None
}

/// Appends `.icns` unless the icon file already has an extension.
fn with_icns_extension(name: &str) -> String {
    if Path::new(name).extension().is_some() {
        name.to_owned()
    } else {
        format!("{name}.icns")
    }
}

#[cfg(test)]
mod tests {
    use super::{locate_icns, with_icns_extension};
    use std::path::Path;

    const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIconFile</key><string>Example</string>
</dict></plist>"#;

    #[test]
    fn appends_icns_extension_only_when_missing() {
        assert_eq!(with_icns_extension("App"), "App.icns");
        assert_eq!(with_icns_extension("App.icns"), "App.icns");
    }

    #[test]
    fn locates_icon_from_info_plist() {
        let root =
            std::env::temp_dir().join(format!("chipacabra-icon-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let resources = root.join("Example.app/Contents/Resources");
        std::fs::create_dir_all(&resources).expect("resources create");
        std::fs::write(root.join("Example.app/Contents/Info.plist"), INFO).expect("plist writes");
        std::fs::write(resources.join("Example.icns"), b"icns").expect("icns writes");
        assert_eq!(
            locate_icns(Path::new(&root.join("Example.app"))),
            Some(resources.join("Example.icns"))
        );
        std::fs::remove_dir_all(root).expect("temp cleans up");
    }
}
