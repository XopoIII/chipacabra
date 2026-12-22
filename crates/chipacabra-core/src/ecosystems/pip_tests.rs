use super::{
    needs_ignore_installed_text, needs_interpreter_text, parse_installed, parse_outdated,
    parse_show_version, unsupported_break_switch_text, with_break_system_packages,
};

#[test]
fn handles_pep668_break_system_packages_flag() {
    assert_eq!(
        with_break_system_packages(&["uninstall", "-y", "example"]),
        ["uninstall", "--break-system-packages", "-y", "example"]
    );
    assert_eq!(with_break_system_packages(&[]), Vec::<String>::new());
    assert!(unsupported_break_switch_text(
        "ERROR: no such option: --break-system-packages"
    ));
    assert!(unsupported_break_switch_text(
        "error: unknown option: --break-system-packages"
    ));
    assert!(!unsupported_break_switch_text(
        "externally-managed-environment"
    ));
    assert!(needs_interpreter_text(
        "ERROR: To modify pip, please run the following command:\nC:\\Python\\python.exe -m pip install --upgrade pip"
    ));
    assert!(needs_interpreter_text(
        "Please run the following command: python -m pip install pip"
    ));
    assert!(!needs_interpreter_text("Successfully installed pip"));
    assert!(needs_ignore_installed_text(
        "pip",
        "error: uninstall-no-record-file\nCannot uninstall pip 26.3"
    ));
    assert!(needs_ignore_installed_text(
        "pip",
        "The package was installed by brew."
    ));
    assert!(!needs_ignore_installed_text("numpy", "installed by brew"));
    assert_eq!(
        parse_show_version("Name: pip\nVersion: 26.3.1\nLocation: /tmp\n").as_deref(),
        Some("26.3.1")
    );
}

#[test]
fn parses_pip_json_outputs() {
    let installed = r#"[{"name":"Requests","version":"2.31.0"},{"name":"bad name","version":"1"}]"#;
    assert_eq!(
        parse_installed(installed),
        vec![("Requests".to_owned(), "2.31.0".to_owned())]
    );
    let outdated = r#"[{"name":"requests","version":"2.31.0","latest_version":"2.32.3"},{"name":"same","version":"1.0","latest_version":"1.0"}]"#;
    let items = parse_outdated(outdated).expect("valid json");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "requests");
    assert_eq!(items[0].available, "2.32.3");
}
