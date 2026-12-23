//! Linux application icons from XDG icon directories.

use std::path::{Path, PathBuf};

use crate::model::InstalledApp;

/// Icon sizes tried in order, preferring a crisp small icon for the GUI.
const SIZES: [&str; 5] = ["64x64", "128x128", "48x48", "96x96", "256x256"];

/// Returns PNG bytes for an installed application icon, when one is found.
pub(super) fn icon_png(app: &InstalledApp) -> Option<Vec<u8>> {
    let name = app.meta.icon.as_deref()?.trim();
    if name.is_empty() {
        return None;
    }
    if name.contains('/') {
        return read_png(Path::new(name));
    }
    let mut candidates = Vec::new();
    for root in icon_roots() {
        for size in SIZES {
            candidates.push(
                root.join("hicolor")
                    .join(size)
                    .join("apps")
                    .join(format!("{name}.png")),
            );
            candidates.push(root.join(size).join("apps").join(format!("{name}.png")));
        }
        candidates.push(root.join("pixmaps").join(format!("{name}.png")));
    }
    candidates.into_iter().find_map(|path| read_png(&path))
}

/// Icon root directories in precedence order.
fn icon_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")))
    {
        roots.push(data_home.join("icons"));
        roots.push(data_home.join("flatpak/exports/share/icons"));
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    roots.extend(
        data_dirs
            .split(':')
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| PathBuf::from(dir).join("icons")),
    );
    roots.push(PathBuf::from("/var/lib/flatpak/exports/share/icons"));
    roots.push(PathBuf::from("/usr/share/pixmaps"));
    let mut unique = Vec::new();
    for root in roots {
        if !unique.contains(&root) {
            unique.push(root);
        }
    }
    unique
}

/// Reads a PNG file up to a reasonable icon size.
fn read_png(path: &Path) -> Option<Vec<u8>> {
    const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    const MAX_BYTES: u64 = 4 * 1024 * 1024;
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    bytes.starts_with(&PNG_SIGNATURE).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::read_png;

    #[test]
    fn reads_png_files_only() {
        let dir = std::env::temp_dir().join(format!("chipacabra-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir creates");
        let png = dir.join("ok.png");
        let text = dir.join("bad.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0]).expect("writes");
        std::fs::write(&text, b"not a png").expect("writes");
        assert!(read_png(&png).is_some());
        assert!(read_png(&text).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
