//! Normalization of the names, publishers and versions reported by installers.

use crate::version::AppVersion;

/// Architecture markers that installers append to display names.
const ARCH_MARKERS: [&str; 6] = [
    "(x64)", "(x86)", "(64-bit)", "(32-bit)", "(64 bit)", "(32 bit)",
];

/// Trims a value and returns `None` when nothing is left.
///
/// Control characters are trimmed too: some installers store names with a
/// trailing NUL in the registry.
pub fn non_empty(raw: &str) -> Option<String> {
    let trimmed = raw.trim_matches(|c: char| c.is_whitespace() || c.is_control());
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Normalizes a display name for matching.
///
/// Lowercases, drops architecture markers and collapses whitespace. The
/// result is only used for comparisons, never shown to the user.
pub fn name(raw: &str) -> String {
    let mut lowered = raw.to_lowercase();
    for marker in ARCH_MARKERS {
        while let Some(index) = lowered.find(marker) {
            lowered.replace_range(index..index + marker.len(), " ");
        }
    }
    collapse(&lowered)
}

/// Normalizes a publisher for matching.
pub fn publisher(raw: &str) -> String {
    let lowered = raw.to_lowercase();
    let trimmed = lowered.trim_end_matches(['.', ',']).trim();
    collapse(trimmed)
}

/// Parses an installer version string, ignoring empty values.
pub fn version(raw: Option<&str>) -> Option<AppVersion> {
    raw.and_then(non_empty)
        .map(|value| AppVersion::parse(&value))
}

/// Collapses runs of whitespace into single spaces.
fn collapse(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{name, non_empty, publisher, version};

    #[test]
    fn strips_architecture_markers_and_case() {
        assert_eq!(name("7-Zip (x64)"), "7-zip");
        assert_eq!(name("  App   (32-bit) Pro "), "app pro");
    }

    #[test]
    fn normalizes_publishers() {
        assert_eq!(publisher("Microsoft Corporation."), "microsoft corporation");
    }

    #[test]
    fn parses_versions_only_when_present() {
        assert!(version(None).is_none());
        assert!(version(Some("  ")).is_none());
        assert_eq!(
            version(Some("1.2.3")).map(|v| v.to_string()),
            Some("1.2.3".to_owned())
        );
    }

    #[test]
    fn empty_values_are_dropped() {
        assert_eq!(non_empty("  \t "), None);
        assert_eq!(non_empty(" value "), Some("value".to_owned()));
        assert_eq!(non_empty(" name\u{0} "), Some("name".to_owned()));
    }
}
