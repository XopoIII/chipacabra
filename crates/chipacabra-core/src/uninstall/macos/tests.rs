use std::path::{Path, PathBuf};

use super::helpers::{expand_home_path, wildcard_match};
use super::scan::MacEnv;
use super::{LeftoverKind, execute_in, plan_in};
use crate::model::{AppMeta, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "chipacabra-uninstall-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir creates");
    dir
}

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent creates");
    }
    std::fs::write(path, content).expect("file writes");
}

fn example_app(home: &Path) -> InstalledApp {
    let bundle = home.join("Applications/Example App.app");
    std::fs::create_dir_all(bundle.join("Contents")).expect("bundle creates");
    InstalledApp {
        entry_id: EntryId::new("macos-app:test"),
        name: "Example App".to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::PkgInstaller,
        install: InstallInfo {
            location: Some(bundle.clone()),
            executable: None,
            exe: None,
        },
        uninstall: None,
        meta: AppMeta {
            bundle_id: Some("dev.example.app".to_owned()),
            receipts: vec!["dev.example.pkg".to_owned()],
            group_ids: vec!["group.shared".to_owned()],
            bundle_path: Some(bundle),
            ..AppMeta::default()
        },
    }
}

const AGENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>dev.example.app.agent</string>
  <key>ProgramArguments</key><array><string>/Applications/Example App.app/Contents/MacOS/helper</string></array>
</dict></plist>"#;

#[test]
#[expect(
    clippy::cognitive_complexity,
    reason = "one test asserts every leftover category"
)]
fn plans_library_containers_launch_agents_and_receipts() {
    let root = temp_dir("plan");
    let home = root.join("home");
    let temp = root.join("tmp");
    std::fs::create_dir_all(&home).expect("home creates");
    std::fs::create_dir_all(temp.as_path()).expect("temp creates");
    let env = MacEnv {
        home: home.clone(),
        system_library: None,
        temp_dir: temp.clone(),
    };
    let app = example_app(&home);
    write(
        &home.join("Library/Caches/dev.example.app/cache.bin"),
        "12345",
    );
    write(
        &home.join("Library/Preferences/dev.example.app.plist"),
        "plist",
    );
    write(
        &home.join("Library/Application Support/Example App/data.db"),
        "data",
    );
    std::fs::create_dir_all(home.join("Library/Containers/dev.example.app")).expect("container");
    std::fs::create_dir_all(home.join("Library/Group Containers/group.shared")).expect("group");
    std::fs::create_dir_all(
        home.join("Library/Saved Application State/dev.example.app.savedState"),
    )
    .expect("saved state");
    write(
        &home.join("Library/LaunchAgents/dev.example.app.agent.plist"),
        AGENT,
    );
    write(&temp.join("dev.example.app.tmp"), "tmp");

    let plan = plan_in(&app, &env);
    assert_eq!(plan.method, "pkg");
    assert_eq!(plan.bundle_id.as_deref(), Some("dev.example.app"));
    let find = |kind: LeftoverKind| plan.items.iter().find(|item| item.kind == kind);
    assert!(find(LeftoverKind::Cache).is_some());
    assert!(find(LeftoverKind::Preferences).is_some());
    assert!(find(LeftoverKind::AppData).is_some());
    assert!(find(LeftoverKind::Container).is_some());
    assert!(find(LeftoverKind::SavedState).is_some());
    assert!(find(LeftoverKind::LaunchAgent).is_some());
    assert!(find(LeftoverKind::Temp).is_some());
    let cache = find(LeftoverKind::Cache).expect("cache item");
    assert_eq!(cache.size, 5);
    assert!(cache.enabled);
    let group = find(LeftoverKind::GroupContainer).expect("group item");
    assert!(group.risky);
    assert!(!group.enabled);
    let receipt = find(LeftoverKind::Receipt).expect("receipt item");
    assert!(receipt.requires_admin);
    assert_eq!(receipt.id, "receipt:dev.example.pkg");
    let permissions = find(LeftoverKind::Permissions).expect("permissions item");
    assert_eq!(permissions.id, "tcc:dev.example.app");
    assert!(plan.admin_required);
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn executes_selected_leftovers_and_removes_bundle() {
    let root = temp_dir("execute");
    let home = root.join("home");
    let temp = root.join("tmp");
    std::fs::create_dir_all(home.join("Library")).expect("library creates");
    std::fs::create_dir_all(temp.as_path()).expect("temp creates");
    let env = MacEnv {
        home: home.clone(),
        system_library: None,
        temp_dir: temp.clone(),
    };
    let app = example_app(&home);
    let cache = home.join("Library/Caches/dev.example.app");
    let prefs = home.join("Library/Preferences/dev.example.app.plist");
    let unrelated = home.join("Library/Caches/other.app");
    write(&cache.join("cache.bin"), "12345");
    write(&prefs, "plist");
    write(&unrelated.join("keep.bin"), "keep");

    let selected = vec![
        cache.to_string_lossy().into_owned(),
        prefs.to_string_lossy().into_owned(),
    ];
    let outcome = execute_in(&app, &env, &selected).expect("uninstall succeeds");
    assert!(outcome.command.is_none());
    assert!(!cache.exists());
    assert!(!prefs.exists());
    assert!(!home.join("Applications/Example App.app").exists());
    assert!(unrelated.exists());
    assert!(outcome.removed_paths.len() >= 3);
    assert!(
        outcome.warnings.is_empty(),
        "no warnings: {:?}",
        outcome.warnings
    );
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn expands_cask_zap_globs() {
    assert!(wildcard_match("com.example.*", "com.example.helper"));
    assert!(!wildcard_match("com.example.*", "com.other.helper"));
    let root = temp_dir("glob");
    write(&root.join("Library/Preferences/com.foo.app.plist"), "a");
    write(
        &root.join("Library/Preferences/com.foo.app.extra.plist"),
        "b",
    );
    let paths = expand_home_path("~/Library/Preferences/com.foo.app.*", &root);
    assert_eq!(paths.len(), 2);
    std::fs::remove_dir_all(root).expect("temp cleans up");
}
