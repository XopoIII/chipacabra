//! Cleanup action definitions and previews for each source.

use std::path::{Path, PathBuf};

use super::MaintenanceAction;

/// Builds actions for one provider.
pub(super) fn provider_actions(provider: &str) -> Vec<MaintenanceAction> {
    match provider {
        "brew" => brew_actions(),
        "npm" => npm_actions(),
        "pip" => pip_actions(),
        "cargo" => cargo_actions(),
        "gem" => gem_actions(),
        "appstore" => appstore_actions(),
        "github" => github_actions(),
        "chipacabra" => chipacabra_actions(),
        _ => Vec::new(),
    }
}

/// Builds one action, calculating preview sizes for its paths.
fn action(
    id: &str,
    provider: &str,
    kind: &str,
    command: Option<&str>,
    paths: Vec<PathBuf>,
    requires_admin: bool,
) -> MaintenanceAction {
    let paths: Vec<String> = paths
        .into_iter()
        .map(|path| path.display().to_string())
        .collect();
    let size = if paths.is_empty() {
        None
    } else {
        Some(
            paths
                .iter()
                .map(|path| path_size(Path::new(path)))
                .fold(0_u64, u64::saturating_add),
        )
    };
    MaintenanceAction {
        id: id.to_owned(),
        provider: provider.to_owned(),
        kind: kind.to_owned(),
        title_key: format!("maintenance.{id}.title"),
        description_key: format!("maintenance.{id}.desc"),
        command: command.map(str::to_owned),
        paths,
        size_bytes: size,
        requires_admin,
    }
}

/// Home directory helper.
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Homebrew's cache directory, honoring `HOMEBREW_CACHE`.
fn homebrew_cache_dir() -> Option<PathBuf> {
    if let Some(cache) = std::env::var_os("HOMEBREW_CACHE")
        && !cache.is_empty()
    {
        return Some(PathBuf::from(cache));
    }
    home_dir().map(|home| home.join("Library/Caches/Homebrew"))
}

/// Homebrew cleanup actions.
fn brew_actions() -> Vec<MaintenanceAction> {
    let downloads = homebrew_cache_dir().map(|dir| dir.join("downloads"));
    let cache = homebrew_cache_dir();
    vec![
        action(
            "brew.cleanup",
            "brew",
            "old",
            Some("brew cleanup --prune=all"),
            downloads.into_iter().collect(),
            false,
        ),
        action(
            "brew.autoremove",
            "brew",
            "old",
            Some("brew autoremove"),
            Vec::new(),
            false,
        ),
        action(
            "brew.cache",
            "brew",
            "cache",
            None,
            cache.into_iter().collect(),
            false,
        ),
    ]
}

/// npm cleanup actions.
fn npm_actions() -> Vec<MaintenanceAction> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let root = home.join(".npm");
    vec![
        action(
            "npm.cache",
            "npm",
            "cache",
            Some("npm cache clean --force"),
            vec![root.join("_cacache")],
            false,
        ),
        action(
            "npm.npx",
            "npm",
            "old",
            None,
            vec![root.join("_npx")],
            false,
        ),
        action(
            "npm.logs",
            "npm",
            "logs",
            None,
            vec![root.join("_logs")],
            false,
        ),
    ]
}

/// pip cache directory for the current platform.
fn pip_cache_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return Some(PathBuf::from(local).join("pip").join("cache"));
    }
    if let Some(home) = home_dir() {
        #[cfg(target_os = "macos")]
        return Some(home.join("Library/Caches/pip"));
        #[cfg(not(target_os = "macos"))]
        return Some(home.join(".cache/pip"));
    }
    None
}

/// pip cleanup actions.
fn pip_actions() -> Vec<MaintenanceAction> {
    vec![action(
        "pip.cache",
        "pip",
        "cache",
        Some("pip cache purge"),
        pip_cache_dir().into_iter().collect(),
        false,
    )]
}

/// Cargo home (`CARGO_HOME` or `~/.cargo`).
fn cargo_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("CARGO_HOME")
        && !home.is_empty()
    {
        return Some(PathBuf::from(home));
    }
    home_dir().map(|home| home.join(".cargo"))
}

/// Cargo cleanup actions.
fn cargo_actions() -> Vec<MaintenanceAction> {
    let Some(root) = cargo_home() else {
        return Vec::new();
    };
    let registry = root.join("registry");
    let git = root.join("git");
    vec![
        action(
            "cargo.cache",
            "cargo",
            "cache",
            None,
            vec![registry.join("cache"), registry.join("src")],
            false,
        ),
        action(
            "cargo.git",
            "cargo",
            "old",
            None,
            vec![git.join("checkouts"), git.join("db")],
            false,
        ),
    ]
}

/// Gem cache directories: user gems and `RubyGems`' spec cache.
fn gem_cache_paths() -> Vec<PathBuf> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    let ruby_dir = home.join(".gem").join("ruby");
    if let Ok(entries) = std::fs::read_dir(&ruby_dir) {
        for entry in entries.flatten() {
            let cache = entry.path().join("cache");
            if cache.is_dir() {
                paths.push(cache);
            }
        }
    }
    let specs = home.join(".gem").join("specs");
    if specs.is_dir() {
        paths.push(specs);
    }
    paths
}

/// User gem directories that have no matching specification (failed installs).
fn gem_orphan_paths() -> Vec<PathBuf> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };
    let ruby_dir = home.join(".gem").join("ruby");
    let Ok(versions) = std::fs::read_dir(&ruby_dir) else {
        return Vec::new();
    };
    let mut orphans = Vec::new();
    for version in versions.flatten() {
        let gems_dir = version.path().join("gems");
        let specs_dir = version.path().join("specifications");
        let Ok(gems) = std::fs::read_dir(&gems_dir) else {
            continue;
        };
        let specs: Vec<String> = match std::fs::read_dir(&specs_dir) {
            Ok(entries) => entries
                .flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.strip_suffix(".gemspec").map(str::to_owned)
                })
                .collect(),
            Err(_) => Vec::new(),
        };
        for gem in gems.flatten() {
            let name = gem.file_name().to_string_lossy().into_owned();
            if !specs.contains(&name) {
                orphans.push(gem.path());
            }
        }
    }
    orphans
}

/// Whether `gem cleanup` needs administrator rights on this machine.
pub(super) fn gem_cleanup_requires_admin() -> bool {
    crate::ecosystems::gem::update_mode(crate::ecosystems::gem::gem_environment())
        == crate::ecosystems::gem::GemUpdateMode::UserInstall
}

/// `RubyGems` cleanup actions.
fn gem_actions() -> Vec<MaintenanceAction> {
    vec![
        action(
            "gem.cleanup",
            "gem",
            "old",
            Some("gem cleanup"),
            Vec::new(),
            gem_cleanup_requires_admin(),
        ),
        action("gem.cache", "gem", "cache", None, gem_cache_paths(), false),
        action("gem.orphans", "gem", "old", None, gem_orphan_paths(), false),
    ]
}

/// App Store cache and download directories on macOS.
fn appstore_paths() -> (Vec<PathBuf>, Vec<PathBuf>) {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = home_dir() else {
            return (Vec::new(), Vec::new());
        };
        let caches = vec![
            home.join("Library/Caches/com.apple.appstore"),
            home.join("Library/Caches/com.apple.appstoreagent"),
            home.join("Library/Caches/com.apple.appstorecomponentsd"),
        ];
        let downloads = std::env::temp_dir()
            .parent()
            .map(|parent| parent.join("C/com.apple.appstore"))
            .into_iter()
            .collect();
        (caches, downloads)
    }
    #[cfg(not(target_os = "macos"))]
    {
        (Vec::new(), Vec::new())
    }
}

/// App Store cleanup actions.
fn appstore_actions() -> Vec<MaintenanceAction> {
    #[cfg(target_os = "macos")]
    {
        let (caches, downloads) = appstore_paths();
        vec![
            action("appstore.cache", "appstore", "cache", None, caches, false),
            action(
                "appstore.downloads",
                "appstore",
                "old",
                None,
                downloads,
                false,
            ),
        ]
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// GitHub provider cache actions.
fn github_actions() -> Vec<MaintenanceAction> {
    let cache = crate::cache::cache_dir().join("github");
    vec![action(
        "github.cache",
        "github",
        "cache",
        None,
        vec![cache],
        false,
    )]
}

/// chipacabra log and temporary cache actions.
fn chipacabra_actions() -> Vec<MaintenanceAction> {
    let logs = crate::cache::cache_dir().join("logs");
    vec![action(
        "chipacabra.logs",
        "chipacabra",
        "logs",
        None,
        vec![logs],
        false,
    )]
}

/// Total size of files under `root`, without following symlinks.
pub(super) fn path_size(root: &Path) -> u64 {
    let mut total = 0_u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&path) {
                for entry in entries.flatten() {
                    stack.push(entry.path());
                }
            }
        } else if metadata.is_file() || metadata.file_type().is_symlink() {
            total = total.saturating_add(metadata.len());
        }
    }
    total
}
