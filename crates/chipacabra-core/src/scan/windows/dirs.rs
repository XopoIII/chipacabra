//! Discovery of applications installed outside the uninstall registry.
//!
//! Some vendors ship installers that never register anything. This walks the
//! usual install roots one application directory at a time and keeps an
//! executable's metadata when it looks like a real application. Anything the
//! registry already knows is skipped: the registry entry is authoritative.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::model::{EntryId, ExeMeta, InstallInfo, InstallSource, InstalledApp, ReportedVersions};
use crate::scan::normalize;
use crate::scan::windows::exe;
use crate::version::AppVersion;

/// Prefix of every [`EntryId`] produced by this scanner.
const ID_PREFIX: &str = "windows-dir:";

/// Executable name fragments that mark helpers, not the application itself.
const HELPER_MARKERS: [&str; 8] = [
    "unins", "update", "setup", "install", "crash", "report", "helper", "service",
];

/// Directory names that never contain applications.
const IGNORED_DIRS: [&str; 21] = [
    "common files",
    "windowsapps",
    "modifiablewindowsapps",
    "package cache",
    "$patchcache$",
    "installshield installation information",
    "dotnet",
    "reference assemblies",
    "microsoft sdks",
    "windows kits",
    // Vendor buckets full of helpers rather than applications, or OS
    // components that are never updated through the uninstall database.
    "adobe",
    "hewlett-packard",
    "hp",
    "ene",
    "easyanticheat_eos",
    "windows defender",
    "windows defender advanced threat protection",
    "windows mail",
    "windows media player",
    "windows photo viewer",
    "internet explorer",
];

/// How deep below an application directory an executable is still considered.
const MAX_DEPTH: usize = 2;

/// Scans the install roots, skipping anything the registry already knows.
///
/// `known_paths` are install locations or executables from registry entries,
/// `known_names` their normalized display names.
pub(super) fn installed_apps(
    known_paths: &[PathBuf],
    known_names: &BTreeSet<String>,
) -> Vec<InstalledApp> {
    let known: BTreeSet<String> = known_paths
        .iter()
        .map(|path| normalized_path(path))
        .collect();
    let mut apps = Vec::new();
    for (root, source) in roots() {
        for dir in application_dirs(&root) {
            let dir_key = normalized_path(&dir);
            if known.iter().any(|path| overlaps(path, &dir_key)) {
                continue;
            }
            let Some(app) = read_app(&dir, source, known_names) else {
                continue;
            };
            apps.push(app);
        }
    }
    apps
}

/// The install roots to scan and how to label what they contain.
fn roots() -> Vec<(PathBuf, InstallSource)> {
    let mut roots = Vec::new();
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(path) = std::env::var_os(variable) {
            roots.push((PathBuf::from(path), InstallSource::ProgramFiles));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let programs = PathBuf::from(local).join("Programs");
        if programs.is_dir() {
            roots.push((programs, InstallSource::LocalAppData));
        }
    }
    roots
}

/// One level of application directories under a root, in sorted order.
fn application_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter(|path| !is_ignored(path))
        .collect();
    dirs.sort();
    dirs
}

/// Whether a directory is known noise rather than an application.
fn is_ignored(dir: &Path) -> bool {
    let name = dir.file_name().map_or_else(String::default, |name| {
        name.to_string_lossy().to_lowercase()
    });
    name.starts_with('.') || IGNORED_DIRS.contains(&name.as_str())
}

/// Builds an application entry from an application directory.
fn read_app(
    dir: &Path,
    source: InstallSource,
    known_names: &BTreeSet<String>,
) -> Option<InstalledApp> {
    let dir_name = dir.file_name()?.to_string_lossy().into_owned();
    let (executable, meta) = main_executable(dir, &dir_name)?;
    let name = meta
        .product_name
        .as_deref()
        .filter(|name| !is_system_name(name))
        .map_or_else(|| dir_name.clone(), str::to_owned);
    if known_names.contains(&normalize::name(&name)) {
        return None;
    }

    let executable_version = meta
        .product_version
        .clone()
        .or_else(|| meta.file_version.clone());
    let version = executable_version.as_deref().map(AppVersion::parse);

    Some(InstalledApp {
        entry_id: EntryId::new(format!("{ID_PREFIX}{}", normalized_path(dir))),
        name,
        publisher: meta.company_name.clone(),
        version,
        reported_versions: ReportedVersions {
            installer: None,
            executable: executable_version,
        },
        source,
        install: InstallInfo {
            location: Some(dir.to_path_buf()),
            executable: Some(executable),
            exe: Some(meta),
        },
        uninstall: None,

        meta: crate::model::AppMeta::default(),
    })
}

/// Whether a product name describes an OS component rather than an app.
fn is_system_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("operating system") || lower.starts_with("microsoft® .net")
}

/// The executable that best represents the application in `dir`.
fn main_executable(dir: &Path, dir_name: &str) -> Option<(PathBuf, ExeMeta)> {
    let mut executables = Vec::new();
    collect_executables(dir, 0, &mut executables);

    executables
        .into_iter()
        .filter_map(|path| {
            let meta = exe::read_exe_meta(&path)?;
            let score = score(&path, &meta, dir_name);
            (score > 0).then_some((score, path, meta))
        })
        .max_by(|left, right| left.0.cmp(&right.0).then_with(|| right.1.cmp(&left.1)))
        .map(|(_, path, meta)| (path, meta))
}

/// Collects `.exe` files up to [`MAX_DEPTH`] levels below `dir`.
fn collect_executables(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_executables(&path, depth + 1, out);
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            out.push(path);
        }
    }
}

/// How much an executable looks like the application's own binary.
fn score(path: &Path, meta: &ExeMeta, dir_name: &str) -> i32 {
    let stem = path.file_stem().map_or_else(String::default, |stem| {
        stem.to_string_lossy().to_lowercase()
    });
    let mut score = 0;
    if meta.product_name.is_some() {
        score += 3;
    }
    if meta.product_version.is_some() || meta.file_version.is_some() {
        score += 3;
    }
    if meta.company_name.is_some() {
        score += 1;
    }
    let normalized_dir = normalize::name(dir_name);
    if !normalized_dir.is_empty()
        && (normalized_dir.contains(&stem) || stem.contains(&normalized_dir))
    {
        score += 2;
    }
    if HELPER_MARKERS.iter().any(|marker| stem.contains(marker)) {
        score -= 10;
    }
    score
}

/// A path as a lowercase string with `\` separators and no trailing separator.
fn normalized_path(path: &Path) -> String {
    path.to_string_lossy()
        .to_lowercase()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_owned()
}

/// Whether one path is the other or lies inside it, on component boundaries.
fn overlaps(left: &str, right: &str) -> bool {
    left == right
        || left
            .strip_prefix(right)
            .is_some_and(|rest| rest.starts_with('\\'))
        || right
            .strip_prefix(left)
            .is_some_and(|rest| rest.starts_with('\\'))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{overlaps, score};
    use crate::model::ExeMeta;

    fn meta() -> ExeMeta {
        ExeMeta {
            product_name: Some("Example".to_owned()),
            company_name: Some("Example Corp".to_owned()),
            file_description: None,
            file_version: Some("1.2.3.4".to_owned()),
            product_version: Some("1.2.3".to_owned()),
        }
    }

    #[test]
    fn path_overlap_respects_component_boundaries() {
        assert!(overlaps(
            r"c:\program files\7-zip",
            r"c:\program files\7-zip"
        ));
        assert!(overlaps(
            r"c:\program files\7-zip\7z.exe",
            r"c:\program files\7-zip"
        ));
        assert!(!overlaps(
            r"c:\program files\7-zip2",
            r"c:\program files\7-zip"
        ));
        assert!(!overlaps(
            r"c:\program files\git",
            r"c:\program files\7-zip"
        ));
    }

    #[test]
    fn scores_the_main_executable_over_helpers() {
        let app = score(
            Path::new(r"C:\Program Files\Example\Example.exe"),
            &meta(),
            "Example",
        );
        let helper = score(
            Path::new(r"C:\Program Files\Example\unins000.exe"),
            &meta(),
            "Example",
        );
        assert!(app > helper);
        assert!(helper < 0);
    }

    #[test]
    fn recognizes_os_component_names() {
        assert!(super::is_system_name(
            "Microsoft® Windows® Operating System"
        ));
        assert!(super::is_system_name("Microsoft® .NET"));
        assert!(!super::is_system_name("Microsoft Office"));
        assert!(!super::is_system_name("Krita"));
    }
}
