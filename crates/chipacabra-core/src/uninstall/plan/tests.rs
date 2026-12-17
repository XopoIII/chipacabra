use super::{
    CommandPlan, appx_command, is_safe_install_location, name_candidates, plan_command,
    shortcut_matches, temp_entry_matches,
};
use crate::model::{
    EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, UninstallInfo,
};
use crate::providers::process::split_args;
use std::path::{Path, PathBuf};

fn app(name: &str, uninstall: Option<UninstallInfo>) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new("test"),
        name: name.to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::WindowsRegistry,
        install: InstallInfo::default(),
        uninstall,

        meta: crate::model::AppMeta::default(),
    }
}

fn info(command: Option<&str>, quiet: Option<&str>, code: Option<&str>) -> UninstallInfo {
    UninstallInfo {
        key: r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Example".to_owned(),
        product_code: code.map(str::to_owned),
        command: command.unwrap_or_default().to_owned(),
        quiet_command: quiet.map(str::to_owned),
    }
}

fn plan(program: &str, args: &[&str]) -> CommandPlan {
    CommandPlan {
        program: program.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    }
}

#[test]
fn uses_the_quiet_uninstall_string_with_quoting() {
    let entry = app(
        "Example",
        Some(info(
            None,
            Some(r#""C:\Program Files\Example\unins000.exe" /VERYSILENT"#),
            None,
        )),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert_eq!(planned.program, r"C:\Program Files\Example\unins000.exe");
    assert!(planned.args.iter().any(|arg| arg == "/VERYSILENT"));
    assert!(planned.args.iter().any(|arg| arg == "/SUPPRESSMSGBOXES"));
    assert!(planned.args.iter().any(|arg| arg == "/NORESTART"));
    assert_eq!(
        planned
            .args
            .iter()
            .filter(|arg| *arg == "/VERYSILENT")
            .count(),
        1
    );
}

#[test]
fn prefers_msi_product_code_over_uninstall_string() {
    let entry = app(
        "Example",
        Some(info(Some(r"msiexec /I{1234}"), None, Some("{1234}"))),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert_eq!(
        planned,
        plan("msiexec", &["/x", "{1234}", "/qn", "/norestart"])
    );
    assert_eq!(planned.display(), "msiexec /x {1234} /qn /norestart");
}

#[test]
fn normalizes_msiexec_install_strings_to_removal() {
    let entry = app(
        "Example",
        Some(info(Some(r"MsiExec.exe /I{ABCD-EF}"), None, None)),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert_eq!(
        planned,
        plan("msiexec", &["/x", "{ABCD-EF}", "/qn", "/norestart"])
    );

    let entry = app(
        "Example",
        Some(info(Some(r"MsiExec.exe /I {ABCD-EF}"), None, None)),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert_eq!(planned.program, "msiexec");
    assert!(planned.args.contains(&"{ABCD-EF}".to_owned()));

    let entry = app(
        "Example",
        Some(info(Some("msiexec /x {ABCD-EF}"), None, None)),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert!(planned.args.contains(&"/qn".to_owned()));
    assert_eq!(planned.args.iter().filter(|arg| *arg == "/qn").count(), 1);
}

#[test]
fn adds_nsis_silent_flag_to_uninstallers() {
    let entry = app(
        "Example",
        Some(info(
            Some(r#""C:\Program Files\Example\Uninstall Example.exe""#),
            None,
            None,
        )),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert_eq!(
        planned.program,
        r"C:\Program Files\Example\Uninstall Example.exe"
    );
    assert_eq!(planned.args, ["/S"]);
}

#[test]
fn keeps_unknown_uninstallers_untouched_and_rejects_empty_commands() {
    let entry = app(
        "Example",
        Some(info(
            Some(r#""C:\Program Files\Example\remove.exe" --all"#),
            None,
            None,
        )),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert_eq!(planned.args, ["--all"]);

    let entry = app("Example", Some(info(Some("   "), None, None)));
    assert_eq!(plan_command(&entry).expect("no error"), None);
    let entry = app("Example", Some(info(None, Some("   "), None)));
    assert!(plan_command(&entry).is_err());
    let entry = app("Example", Some(info(None, None, None)));
    assert_eq!(plan_command(&entry).expect("no error"), None);
    let entry = app("Example", None);
    assert_eq!(plan_command(&entry).expect("no error"), None);
}

#[test]
fn builds_remove_appx_package_command_with_escaping() {
    let command = appx_command("Example.App_abc123");
    assert!(command.starts_with("powershell.exe "));
    assert!(command.contains("Remove-AppxPackage"));
    assert!(command.contains("-PackageFamilyName 'Example.App_abc123'"));
    let parts = split_args(&command);
    assert_eq!(parts[0], "powershell.exe");
    assert!(parts.contains(&"-Command".to_owned()));
    assert!(
        parts
            .last()
            .is_some_and(|script| script.contains("| Remove-AppxPackage"))
    );

    let escaped = appx_command("Evil'Family");
    assert!(escaped.contains("'Evil''Family'"));

    let entry = app(
        "Example App",
        Some(UninstallInfo {
            key: String::new(),
            product_code: None,
            command: String::new(),
            quiet_command: Some(command.clone()),
        }),
    );
    let planned = plan_command(&entry).expect("plan builds").expect("a plan");
    assert_eq!(planned.program, "powershell.exe");
    assert!(
        planned
            .args
            .last()
            .is_some_and(|script| script.contains("Get-AppxPackage"))
    );
    assert!(
        planned
            .args
            .last()
            .is_some_and(|script| script.contains("Remove-AppxPackage"))
    );
}

#[test]
fn accepts_only_locations_strictly_inside_roots() {
    let roots = vec![
        PathBuf::from(r"C:\Program Files"),
        PathBuf::from(r"C:\Users\x\AppData\Local\Programs"),
    ];
    assert!(is_safe_install_location(
        Path::new(r"C:\Program Files\Example"),
        &roots
    ));
    assert!(is_safe_install_location(
        Path::new(r"c:\program files\Example\sub\"),
        &roots
    ));
    assert!(!is_safe_install_location(
        Path::new(r"C:\Program Files"),
        &roots
    ));
    assert!(!is_safe_install_location(
        Path::new(r"C:\Program Files\..\Windows"),
        &roots
    ));
    assert!(!is_safe_install_location(
        Path::new(r"C:\Other\Example"),
        &roots
    ));
    assert!(!is_safe_install_location(
        Path::new(r"C:\Program Files Other\Example"),
        &roots
    ));
}

#[test]
fn matches_temp_entries_and_shortcuts_by_name() {
    let candidates = name_candidates("7-Zip 26.02 (x64)");
    assert!(candidates.contains(&"7zip".to_owned()));
    assert!(temp_entry_matches("7zip-setup.tmp", &candidates));
    assert!(temp_entry_matches("7ZipInstall", &candidates));
    assert!(!temp_entry_matches("unrelated.tmp", &candidates));
    assert!(shortcut_matches("7-Zip.lnk", &candidates));
    assert!(!shortcut_matches("Not 7-Zip.lnk", &candidates));

    let candidates = name_candidates("Firefox");
    assert_eq!(candidates, ["firefox"]);
    assert!(temp_entry_matches("firefox", &candidates));
    assert!(!temp_entry_matches("other-nightly.tmp", &candidates));

    let candidates = name_candidates("App");
    assert_eq!(candidates, ["app"]);
    assert!(!temp_entry_matches("anything", &candidates));
    assert!(!temp_entry_matches("app-cache.tmp", &candidates));
    assert!(temp_entry_matches("App", &candidates));
}
