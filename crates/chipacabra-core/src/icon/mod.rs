//! Native application icons converted to small PNG data URLs for the GUI.
//!
//! macOS extracts the bundle's `.icns` through `sips`; Windows reads the
//! executable's associated icon through the shell and GDI. Results are cached
//! by source path and modification time so repeated checks stay fast.

use base64::Engine as _;

use crate::model::InstalledApp;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// Returns a 64x64 PNG icon for an installed application, when one is available.
pub fn icon_png(app: &InstalledApp) -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    {
        macos::icon_png(app)
    }
    #[cfg(windows)]
    {
        windows::icon_png(app)
    }
    #[cfg(target_os = "linux")]
    {
        linux::icon_png(app)
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = app;
        None
    }
}

/// Returns the application icon as a `data:image/png;base64,...` URL.
pub fn icon_data_url(app: &InstalledApp) -> Option<String> {
    let png = icon_png(app)?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

/// Short stable cache key for a source path and modification time.
#[cfg(any(windows, target_os = "macos"))]
pub(super) fn cache_key(prefix: &str, source: &std::path::Path) -> String {
    use sha2::{Digest as _, Sha256};
    let modified = std::fs::metadata(source)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs());
    let mut hasher = Sha256::new();
    hasher.update(prefix.as_bytes());
    hasher.update(source.to_string_lossy().as_bytes());
    hasher.update(modified.to_le_bytes());
    let digest = hasher.finalize();
    digest.iter().take(16).fold(String::new(), |mut out, byte| {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Cache file path for an icon key.
#[cfg(any(windows, target_os = "macos"))]
pub(super) fn cache_path(key: &str) -> std::path::PathBuf {
    crate::cache::cache_dir()
        .join("icons")
        .join(format!("{key}.png"))
}

/// Encodes RGBA pixels as PNG.
#[cfg(windows)]
pub(super) fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
        writer.finish().ok()?;
    }
    Some(out)
}
