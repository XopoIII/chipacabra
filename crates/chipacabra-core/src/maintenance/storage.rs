//! Cleanup actions for build artifacts and OS or application caches that are
//! not owned by an update provider.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::MaintenanceAction;
use super::actions::{action, home_dir};

/// Directory name that marks a Cargo build directory.
const TARGET_DIR: &str = "target";
/// Marker file Cargo writes into its build directories.
const CACHEDIR_TAG: &str = "CACHEDIR.TAG";
/// Deepest directory level searched under a project root.
const MAX_PROJECT_DEPTH: usize = 4;

/// Identifier, kind and paths of one system cache action.
type SystemAction = (&'static str, &'static str, Vec<PathBuf>);

/// Builds cleanup actions for storage outside package-manager caches.
pub(super) fn storage_actions() -> Vec<MaintenanceAction> {
    let mut actions = Vec::new();
    let targets = cargo_targets();
    if !targets.is_empty() {
        actions.push(action(
            "storage.cargo-targets",
            "storage",
            "old",
            None,
            targets,
            false,
        ));
    }
    let browser_caches = existing_paths(&browser_cache_paths());
    if !browser_caches.is_empty() {
        actions.push(action(
            "storage.browser-caches",
            "storage",
            "cache",
            None,
            browser_caches,
            false,
        ));
    }
    let app_caches = existing_paths(&app_cache_paths());
    if !app_caches.is_empty() {
        actions.push(action(
            "storage.app-caches",
            "storage",
            "cache",
            None,
            app_caches,
            false,
        ));
    }
    let temp = std::env::temp_dir();
    if temp.is_dir() {
        actions.push(action(
            "storage.temp",
            "storage",
            "cache",
            None,
            vec![temp],
            false,
        ));
    }
    let user_logs = existing_paths(&user_log_paths());
    if !user_logs.is_empty() {
        actions.push(action(
            "storage.user-logs",
            "storage",
            "logs",
            None,
            user_logs,
            false,
        ));
    }
    for (id, kind, paths) in system_cache_paths() {
        if !paths.is_empty() {
            actions.push(action(id, "storage", kind, None, paths, true));
        }
    }
    actions
}

/// Project roots searched for Cargo `target` directories.
fn project_roots() -> Vec<PathBuf> {
    if let Some(raw) = std::env::var_os("CHIPACABRA_PROJECT_ROOTS") {
        let configured: Vec<PathBuf> = std::env::split_paths(&raw)
            .filter(|path| !path.as_os_str().is_empty() && path.is_dir())
            .collect();
        if !configured.is_empty() {
            return configured;
        }
    }
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    ["Programming", "Projects", "Developer", "src", "code"]
        .iter()
        .map(|name| home.join(name))
        .filter(|path| path.is_dir())
        .collect()
}

/// Finds Cargo build directories under the configured project roots.
fn cargo_targets() -> Vec<PathBuf> {
    cargo_targets_in(&project_roots())
}

/// Finds `target` directories with a `CACHEDIR.TAG` under explicit roots.
fn cargo_targets_in(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = BTreeSet::new();
    for root in roots {
        if root.is_dir() {
            collect_targets(root, 0, &mut found);
        }
    }
    found.into_iter().collect()
}

/// Recursively searches one directory tree for Cargo target directories.
fn collect_targets(dir: &Path, depth: usize, found: &mut BTreeSet<PathBuf>) {
    if let Some(target) = cargo_target_at(dir) {
        found.insert(target);
        return;
    }
    if depth >= MAX_PROJECT_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() || path.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || is_skipped_dir(&name) {
            continue;
        }
        collect_targets(&path, depth + 1, found);
    }
}

/// Returns the Cargo target directory inside `dir`, when it carries the marker.
fn cargo_target_at(dir: &Path) -> Option<PathBuf> {
    let target = dir.join(TARGET_DIR);
    target.join(CACHEDIR_TAG).is_file().then_some(target)
}

/// Directory names that never contain user project build artifacts worth scanning.
fn is_skipped_dir(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | "vendor" | "dist" | "build" | "venv" | ".venv" | "target"
    )
}

/// Keeps existing paths from a candidate list.
fn existing_paths(candidates: &[PathBuf]) -> Vec<PathBuf> {
    candidates
        .iter()
        .filter(|path| path.exists())
        .cloned()
        .collect()
}

/// Browser caches and updater download caches.
fn browser_cache_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = home_dir() else {
            return Vec::new();
        };
        vec![
            home.join("Library/Caches/Google/Chrome"),
            home.join("Library/Caches/BraveSoftware"),
            home.join("Library/Caches/Microsoft Edge"),
            home.join("Library/Application Support/Google/GoogleUpdater/crx_cache"),
        ]
    }
    #[cfg(windows)]
    {
        windows_browser_cache_paths()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Vec::new()
    }
}

/// Windows browser cache directories across Chromium profiles and Firefox.
#[cfg(windows)]
fn windows_browser_cache_paths() -> Vec<PathBuf> {
    let Some(local) = local_app_data() else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    let roots = [
        local.join("Google/Chrome/User Data"),
        local.join("Microsoft/Edge/User Data"),
        local.join("BraveSoftware/Brave-Browser/User Data"),
        local.join("Chromium/User Data"),
        local.join("Yandex/YandexBrowser/User Data"),
    ];
    let cache_dirs = [
        "Cache",
        "Code Cache",
        "GPUCache",
        "GrShaderCache",
        "ShaderCache",
        "DawnGraphiteCache",
        "DawnWebGPUCache",
    ];
    for root in roots {
        for profile in browser_profiles(&root) {
            for name in cache_dirs {
                push_existing_dir(&mut paths, profile.join(name));
            }
        }
        push_existing_dir(&mut paths, root.join("ShaderCache"));
    }
    push_existing_dir(&mut paths, local.join("Google/GoogleUpdater/crx_cache"));
    let firefox = local.join("Mozilla/Firefox/Profiles");
    if let Ok(entries) = std::fs::read_dir(firefox) {
        for profile in entries.flatten().map(|entry| entry.path()) {
            if profile.is_dir() {
                push_existing_dir(&mut paths, profile.join("cache2"));
            }
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

/// Chromium profile directories (`Default` and `Profile *`) under one root.
#[cfg(windows)]
fn browser_profiles(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut profiles: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_dir()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name == "Default" || name.starts_with("Profile "))
        })
        .collect();
    profiles.sort();
    profiles
}

/// Adds an existing directory to a cleanup candidate list.
#[cfg(windows)]
fn push_existing_dir(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if path.is_dir() {
        paths.push(path);
    }
}

/// Windows `%LOCALAPPDATA%` directory.
#[cfg(windows)]
fn local_app_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Windows `%APPDATA%` directory.
#[cfg(windows)]
fn roaming_app_data() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Re-downloadable caches owned by editors and local AI assistants.
fn app_cache_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = home_dir() else {
            return Vec::new();
        };
        vec![
            home.join("Library/Application Support/Zed/languages"),
            home.join("Library/Application Support/Zed/node"),
            home.join("Library/Application Support/TabNine"),
        ]
    }
    #[cfg(windows)]
    {
        let mut paths = Vec::new();
        if let Some(local) = local_app_data() {
            let zed = local.join("Zed");
            for name in ["languages", "node", "hang_traces"] {
                push_existing_dir(&mut paths, zed.join(name));
            }
            push_existing_dir(&mut paths, local.join("TabNine"));
        }
        if let Some(roaming) = roaming_app_data() {
            let code = roaming.join("Code");
            for name in [
                "Cache",
                "CachedData",
                "CachedExtensionVSIXs",
                "Code Cache",
                "GPUCache",
            ] {
                push_existing_dir(&mut paths, code.join(name));
            }
            push_existing_dir(&mut paths, roaming.join("TabNine"));
        }
        paths
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Vec::new()
    }
}

/// User log directories cleaned by age.
fn user_log_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = home_dir() else {
            return Vec::new();
        };
        vec![home.join("Library/Logs")]
    }
    #[cfg(windows)]
    {
        let mut paths = Vec::new();
        if let Some(local) = local_app_data() {
            push_existing_dir(&mut paths, local.join("CrashDumps"));
        }
        if let Some(roaming) = roaming_app_data() {
            push_existing_dir(&mut paths, roaming.join("Code").join("logs"));
        }
        paths
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Vec::new()
    }
}

/// System caches that require administrator authorisation on macOS.
#[cfg(target_os = "macos")]
fn system_cache_paths() -> Vec<SystemAction> {
    let simulator = PathBuf::from("/Library/Developer/CoreSimulator/Caches/dyld");
    let diagnostics = vec![
        PathBuf::from("/private/var/db/diagnostics"),
        PathBuf::from("/private/var/db/uuidtext"),
    ];
    vec![
        (
            "storage.simulator-caches",
            "cache",
            existing_paths(&[simulator]),
        ),
        ("storage.system-logs", "logs", existing_paths(&diagnostics)),
    ]
}

/// System caches that require administrator authorisation on Windows.
#[cfg(windows)]
fn system_cache_paths() -> Vec<SystemAction> {
    let system_root =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let program_data = std::env::var_os("ProgramData")
        .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
    let update = vec![
        system_root.join("SoftwareDistribution/Download"),
        system_root.join(
            "ServiceProfiles/NetworkService/AppData/Local/Microsoft/Windows/DeliveryOptimization/Cache",
        ),
    ];
    let wer = program_data.join("Microsoft/Windows/WER");
    vec![
        ("storage.windows-update", "cache", existing_paths(&update)),
        (
            "storage.windows-error-reports",
            "logs",
            existing_paths(&[wer.join("ReportArchive"), wer.join("ReportQueue")]),
        ),
    ]
}

/// No system-wide cache actions on other platforms.
#[cfg(not(any(target_os = "macos", windows)))]
fn system_cache_paths() -> Vec<SystemAction> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::{cargo_targets_in, existing_paths};

    fn make_target(root: &std::path::Path) -> std::path::PathBuf {
        let target = root.join("target");
        std::fs::create_dir_all(&target).expect("target dir creates");
        std::fs::write(
            target.join("CACHEDIR.TAG"),
            b"Signature: 8a477f597d28d172789f06886806bc55",
        )
        .expect("tag writes");
        target
    }

    #[test]
    fn finds_nested_cargo_targets_with_markers_only() {
        let root = std::env::temp_dir().join(format!(
            "chipacabra-storage-targets-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let alpha = root.join("alpha");
        let nested = root.join("beta/crates/app");
        let bare = root.join("gamma");
        let skipped = root.join("node_modules/hidden");
        std::fs::create_dir_all(&alpha).expect("alpha creates");
        std::fs::create_dir_all(&nested).expect("nested creates");
        std::fs::create_dir_all(&skipped).expect("skipped creates");
        std::fs::create_dir_all(bare.join("target")).expect("bare target creates");
        let alpha_target = make_target(&alpha);
        let nested_target = make_target(&nested);
        let skipped_target = make_target(&skipped);

        let found = cargo_targets_in(std::slice::from_ref(&root));
        assert_eq!(found, vec![alpha_target, nested_target]);
        assert!(!found.contains(&skipped_target));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn keeps_only_existing_paths() {
        let root = std::env::temp_dir().join(format!(
            "chipacabra-storage-existing-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("root creates");
        let missing = root.join("missing");
        let kept = existing_paths(&[root.clone(), missing]);
        assert_eq!(kept, vec![root.clone()]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
