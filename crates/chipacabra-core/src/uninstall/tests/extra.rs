use super::*;

#[test]
fn registry_delete_failure_becomes_a_warning() {
    let root = temp_root("keyfail");
    let env = env_for(&root);
    let key = r"HKCU\Software\Vendor\App";
    let entry = app("App", None, Some(info(Some("remove.exe"), key)));
    let mut system = FakeSystem {
        key_exists: true,
        delete_ok: false,
        export_ok: true,
        ..FakeSystem::default()
    };
    let outcome = uninstall_in(&entry, &env, &mut system).expect("runs");
    assert_eq!(outcome.removed_registry_keys, Vec::<String>::new());
    assert_eq!(outcome.warnings.len(), 1);
    assert!(outcome.warnings[0].contains("denied"));
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn registry_export_failure_keeps_the_key() {
    let root = temp_root("keyexportfail");
    let env = env_for(&root);
    let key = r"HKCU\Software\Vendor\App";
    let entry = app("App", None, Some(info(Some("remove.exe"), key)));
    let mut system = FakeSystem {
        key_exists: true,
        delete_ok: true,
        export_ok: false,
        ..FakeSystem::default()
    };
    let outcome = uninstall_in(&entry, &env, &mut system).expect("runs");
    assert_eq!(outcome.removed_registry_keys, Vec::<String>::new());
    assert!(
        outcome
            .kept_paths
            .iter()
            .any(|path| path.to_string_lossy() == key),
        "key should be reported as kept"
    );
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("cannot back up registry key"))
    );
    assert!(
        !system
            .calls
            .iter()
            .any(|call| call.1.first().map(String::as_str) == Some("delete")),
        "registry key must not be deleted without a backup"
    );
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn missing_quarantine_session_keeps_user_files() {
    let root = temp_root("nosession");
    let env = env_for(&root);
    let install_dir = root.join("LocalPrograms").join("Portable");
    write_file(&install_dir.join("portable.exe"), "exe");
    let entry = app("Portable", Some(&install_dir), None);
    let mut system = FakeSystem::default();
    let mut no_session = None;
    let outcome = super::super::uninstall_in_with(&entry, &env, &mut system, &mut no_session)
        .expect("uninstall runs without deleting");
    assert!(install_dir.exists(), "file must stay without quarantine");
    assert_eq!(outcome.removed_paths, Vec::<PathBuf>::new());
    assert!(outcome.kept_paths.contains(&install_dir));
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.contains("quarantine is unavailable"))
    );
    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn missing_registry_key_is_not_deleted_again() {
    let root = temp_root("nokey");
    let env = env_for(&root);
    let key = r"HKCU\Software\Vendor\App";
    let entry = app("App", None, Some(info(Some("remove.exe"), key)));
    let mut system = FakeSystem {
        key_exists: false,
        ..FakeSystem::default()
    };
    let outcome = uninstall_in(&entry, &env, &mut system).expect("runs");
    assert_eq!(outcome.removed_registry_keys, Vec::<String>::new());
    assert_eq!(system.calls.len(), 2);
    assert_eq!(system.calls[1].1[0], "query");
    std::fs::remove_dir_all(root).expect("temp cleans up");
}
