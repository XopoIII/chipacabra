//! Maintenance demo fixtures for the TUI screenshot exporter.

use chipacabra_core::maintenance::MaintenanceAction;

pub(crate) fn demo_maintenance() -> Vec<MaintenanceAction> {
    vec![
        MaintenanceAction {
            id: "brew.cleanup".to_owned(),
            provider: "brew".to_owned(),
            target: None,
            kind: "old".to_owned(),
            title_key: "maintenance.brew.cleanup.title".to_owned(),
            description_key: "maintenance.brew.cleanup.desc".to_owned(),
            command: Some("brew cleanup --prune=all".to_owned()),
            paths: vec!["~/Library/Caches/Homebrew".to_owned()],
            path_details: vec![chipacabra_core::maintenance::MaintenancePath {
                path: "~/Library/Caches/Homebrew".to_owned(),
                size_bytes: 842 * 1024 * 1024,
            }],
            size_bytes: Some(842 * 1024 * 1024),
            requires_admin: false,
        },
        MaintenanceAction {
            id: "cargo.cache".to_owned(),
            provider: "cargo".to_owned(),
            target: None,
            kind: "cache".to_owned(),
            title_key: "maintenance.cargo.cache.title".to_owned(),
            description_key: "maintenance.cargo.cache.desc".to_owned(),
            command: None,
            paths: vec!["~/.cargo/registry/cache".to_owned()],
            path_details: vec![chipacabra_core::maintenance::MaintenancePath {
                path: "~/.cargo/registry/cache".to_owned(),
                size_bytes: 615 * 1024 * 1024,
            }],
            size_bytes: Some(615 * 1024 * 1024),
            requires_admin: false,
        },
        MaintenanceAction {
            id: "npm.cache".to_owned(),
            provider: "npm".to_owned(),
            target: None,
            kind: "cache".to_owned(),
            title_key: "maintenance.npm.cache.title".to_owned(),
            description_key: "maintenance.npm.cache.desc".to_owned(),
            command: Some("npm cache clean --force".to_owned()),
            paths: vec!["~/.npm/_cacache".to_owned()],
            path_details: vec![chipacabra_core::maintenance::MaintenancePath {
                path: "~/.npm/_cacache".to_owned(),
                size_bytes: 328 * 1024 * 1024,
            }],
            size_bytes: Some(328 * 1024 * 1024),
            requires_admin: false,
        },
        MaintenanceAction {
            id: "wsl.apt.cache".to_owned(),
            provider: "wsl".to_owned(),
            target: Some("Ubuntu".to_owned()),
            kind: "cache".to_owned(),
            title_key: "maintenance.wsl.apt.cache.title".to_owned(),
            description_key: "maintenance.wsl.apt.cache.desc".to_owned(),
            command: Some("wsl -d Ubuntu -- sudo apt-get clean".to_owned()),
            paths: vec!["/var/cache/apt/archives".to_owned()],
            path_details: vec![chipacabra_core::maintenance::MaintenancePath {
                path: "/var/cache/apt/archives".to_owned(),
                size_bytes: 290 * 1024 * 1024,
            }],
            size_bytes: Some(290 * 1024 * 1024),
            requires_admin: false,
        },
        MaintenanceAction {
            id: "storage.browser-caches".to_owned(),
            provider: "storage".to_owned(),
            target: None,
            kind: "cache".to_owned(),
            title_key: "maintenance.storage.browser-caches.title".to_owned(),
            description_key: "maintenance.storage.browser-caches.desc".to_owned(),
            command: None,
            paths: vec!["~/Library/Caches/Google/Chrome".to_owned()],
            path_details: vec![chipacabra_core::maintenance::MaintenancePath {
                path: "~/Library/Caches/Google/Chrome".to_owned(),
                size_bytes: 1_180 * 1024 * 1024,
            }],
            size_bytes: Some(1_180 * 1024 * 1024),
            requires_admin: false,
        },
    ]
}
