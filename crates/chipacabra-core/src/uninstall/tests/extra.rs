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
        ..FakeSystem::default()
    };
    let outcome = uninstall_in(&entry, &env, &mut system).expect("runs");
    assert_eq!(outcome.removed_registry_keys, Vec::<String>::new());
    assert_eq!(outcome.warnings.len(), 1);
    assert!(outcome.warnings[0].contains("denied"));
    std::fs::remove_dir_all(root).expect("temp cleans up");
}
