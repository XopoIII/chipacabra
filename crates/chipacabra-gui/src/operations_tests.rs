use super::claims::normalize_path;
use super::{
    ClaimSet, OperationRegistry, conflict_message, conflicting_resource, global_claims,
    maintenance_claims, paths_overlap, uninstall_claims, update_claims,
};
use chipacabra_core::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstalledApp, ReportedVersions, Scope, UpdateOrigin,
};
use std::path::Path;

fn update(provider: &str, package: &str, location: Option<&str>) -> AppUpdate {
    AppUpdate {
        app: InstalledApp {
            entry_id: EntryId::new(format!("entry:{package}")),
            name: package.to_owned(),
            publisher: None,
            version: None,
            reported_versions: ReportedVersions::default(),
            source: chipacabra_core::model::InstallSource::PackageManager,
            install: InstallInfo {
                location: location.map(Into::into),
                ..InstallInfo::default()
            },
            uninstall: None,
            meta: AppMeta {
                bundle_id: Some(format!("com.example.{package}")),
                ..AppMeta::default()
            },
        },
        package: package.to_owned(),
        available: "2.0".to_owned(),
        provider: provider.to_owned(),
        source: None,
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    }
}

#[test]
fn allows_disjoint_apps_and_blocks_same_target() {
    let first = update_claims(&[update("brew", "git", Some("/opt/homebrew/Cellar/git"))]);
    let second = update_claims(&[update("npm", "eslint", Some("/usr/local/lib/eslint"))]);
    let same = uninstall_claims(
        &update("brew", "git", Some("/opt/homebrew/Cellar/git")),
        "brew:git",
    );
    assert!(conflicting_resource(&first, &second).is_none());
    assert!(conflicting_resource(&first, &same).is_some());
}

#[test]
fn blocks_path_ancestors_and_manager_caches() {
    assert!(paths_overlap(
        "/Applications/Foo.app",
        "/Applications/Foo.app/Contents"
    ));
    assert!(!paths_overlap(
        "/Applications/Foo.app",
        "/Applications/Foo2.app"
    ));
    let update = update_claims(&[update("brew", "ruby", Some("/opt/homebrew/Cellar/ruby"))]);
    let cleanup = maintenance_claims("brew", "brew.cache", None);
    let conflict = conflicting_resource(&update, &cleanup).expect("provider conflict");
    assert!(conflict.contains("brew"));
    let npm_cleanup = maintenance_claims("npm", "npm.cache", None);
    assert!(conflicting_resource(&update, &npm_cleanup).is_none());
    let storage = maintenance_claims("storage", "storage.app-caches", None);
    assert!(storage.global);
}

#[test]
fn system_update_is_exclusive() {
    let mut system = update("macos-update", "macOS", None);
    system.scope = Scope::Host;
    let claims = update_claims(&[system]);
    assert!(claims.global);
    assert!(claims.identities.contains("bundle:com.example.macos"));
}

#[test]
fn normalizes_paths_and_resolves_relative_segments() {
    let path = normalize_path(Path::new("/tmp/../tmp/./chipacabra-test-missing/.."));
    assert!(path.contains("tmp"));
    assert!(!path.contains(".."));
}

#[test]
fn registry_accepts_parallel_disjoint_and_rejects_conflicts() {
    let registry = OperationRegistry::default();
    let first = registry
        .begin(
            "install",
            "Installing A",
            update_claims(&[update("brew", "a", Some("/opt/homebrew/Cellar/a"))]),
            None,
        )
        .expect("first starts");
    let second = registry
        .begin(
            "uninstall",
            "Removing B",
            uninstall_claims(
                &update("npm", "b", Some("/usr/local/lib/b")),
                "uptodate:npm:b",
            ),
            None,
        )
        .expect("disjoint starts");
    let conflict = registry
        .begin(
            "uninstall",
            "Removing A",
            uninstall_claims(
                &update("brew", "a", Some("/opt/homebrew/Cellar/a")),
                "brew:a",
            ),
            None,
        )
        .expect_err("same app conflicts");
    assert!(conflict.contains("operation conflict"));
    assert_eq!(registry.active_views().len(), 2);
    assert!(registry.cancel(&first.id));
    assert!(first.token().is_requested());
    drop(second);
    assert_eq!(registry.active_views().len(), 1);
    let global = registry
        .begin("self-update", "Updating app", global_claims(), None)
        .expect_err("global blocked");
    assert!(global.contains("operation conflict"));
}

#[test]
fn update_history_origin_is_preserved_in_claims() {
    let mut update = update("roblox", "Roblox", None);
    assert_eq!(update.origin(), UpdateOrigin::Application);
    update.scope = Scope::Wsl {
        distro: "Ubuntu".to_owned(),
    };
    let claims: ClaimSet = update_claims(&[update]);
    assert!(claims.providers.contains("wsl:Ubuntu"));
    assert!(!claims.global);
    assert!(conflict_message("A", "B", "x").contains('A'));
}
