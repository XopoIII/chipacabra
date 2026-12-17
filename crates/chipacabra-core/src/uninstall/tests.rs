use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{CommandOutcome, Environment, System, UninstallError, uninstall_in};
use crate::model::{
    EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, UninstallInfo,
};

type Call = (String, Vec<String>, Duration);

#[derive(Default)]
struct FakeSystem {
    calls: Vec<Call>,
    key_exists: bool,
    delete_ok: bool,
    outcomes: VecDeque<CommandOutcome>,
}

impl System for FakeSystem {
    fn run(
        &mut self,
        program: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandOutcome, UninstallError> {
        self.calls.push((
            program.to_owned(),
            args.iter().map(|arg| (*arg).to_owned()).collect(),
            timeout,
        ));
        if program == "reg" {
            let success = match args.first().copied() {
                Some("query") => self.key_exists,
                Some("delete") => self.delete_ok,
                _ => false,
            };
            return Ok(CommandOutcome {
                success,
                stderr: if success {
                    String::new()
                } else {
                    "denied".to_owned()
                },
            });
        }
        Ok(self.outcomes.pop_front().unwrap_or(CommandOutcome {
            success: true,
            stderr: String::new(),
        }))
    }
}

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "chipacabra-uninstall-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root creates");
    root
}

fn env_for(root: &Path) -> Environment {
    Environment {
        install_roots: vec![root.join("ProgramFiles"), root.join("LocalPrograms")],
        temp_dir: root.join("Temp"),
        shortcut_dirs: vec![root.join("StartMenu"), root.join("Desktop")],
    }
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent creates");
    }
    std::fs::write(path, text).expect("file writes");
}

fn app(name: &str, location: Option<&Path>, uninstall: Option<UninstallInfo>) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new("test"),
        name: name.to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::WindowsRegistry,
        install: InstallInfo {
            location: location.map(Path::to_path_buf),
            executable: None,
            exe: None,
        },
        uninstall,

        meta: crate::model::AppMeta::default(),
    }
}

fn info(quiet: Option<&str>, key: &str) -> UninstallInfo {
    UninstallInfo {
        key: key.to_owned(),
        product_code: None,
        command: String::new(),
        quiet_command: quiet.map(str::to_owned),
    }
}

#[test]
fn runs_uninstaller_and_removes_registry_and_install_dir() {
    let root = temp_root("full");
    let env = env_for(&root);
    let install_dir = root.join("ProgramFiles").join("ExampleApp");
    write_file(&install_dir.join("leftover.dll"), "left");
    let key = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\ExampleApp";
    let entry = app(
        "ExampleApp",
        Some(&install_dir),
        Some(info(
            Some(r#""C:\Program Files\ExampleApp\unins000.exe" /VERYSILENT"#),
            key,
        )),
    );
    let mut system = FakeSystem {
        key_exists: true,
        delete_ok: true,
        ..FakeSystem::default()
    };

    let outcome = uninstall_in(&entry, &env, &mut system).expect("uninstall succeeds");

    let command = outcome.command.as_deref().unwrap_or("");
    assert!(command.contains("unins000.exe"));
    assert_eq!(outcome.removed_registry_keys, [key]);
    assert_eq!(outcome.kept_paths, Vec::<PathBuf>::new());
    assert_eq!(outcome.warnings, Vec::<String>::new());
    assert!(!install_dir.exists());
    assert_eq!(outcome.removed_paths, [install_dir]);
    assert_eq!(
        system.calls[0].0,
        r"C:\Program Files\ExampleApp\unins000.exe"
    );
    assert!(system.calls[0].1.contains(&"/VERYSILENT".to_owned()));
    assert_eq!(system.calls[1].1, ["query", key]);
    assert_eq!(system.calls[2].1, ["delete", key, "/f"]);

    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn cleans_temp_entries_and_shortcuts_by_name() {
    let root = temp_root("leftovers");
    let env = env_for(&root);
    write_file(&env.temp_dir.join("ExampleApp-cache.tmp"), "tmp");
    std::fs::create_dir_all(env.temp_dir.join("exampleapp")).expect("temp dir creates");
    write_file(&env.temp_dir.join("unrelated.tmp"), "keep");
    write_file(&env.shortcut_dirs[0].join("ExampleApp.lnk"), "lnk");
    write_file(
        &env.shortcut_dirs[0].join("Vendor").join("ExampleApp.lnk"),
        "lnk",
    );
    write_file(&env.shortcut_dirs[1].join("ExampleApp.lnk"), "lnk");
    write_file(&env.shortcut_dirs[1].join("Other.lnk"), "keep");
    let entry = app("ExampleApp", None, Some(info(Some("remove.exe"), "")));
    let mut system = FakeSystem::default();

    let outcome = uninstall_in(&entry, &env, &mut system).expect("uninstall succeeds");

    assert_eq!(outcome.removed_paths.len(), 5);
    assert!(!env.temp_dir.join("ExampleApp-cache.tmp").exists());
    assert!(!env.temp_dir.join("exampleapp").exists());
    assert!(env.temp_dir.join("unrelated.tmp").exists());
    assert!(!env.shortcut_dirs[0].join("ExampleApp.lnk").exists());
    assert!(
        !env.shortcut_dirs[0]
            .join("Vendor")
            .join("ExampleApp.lnk")
            .exists()
    );
    assert!(!env.shortcut_dirs[1].join("ExampleApp.lnk").exists());
    assert!(env.shortcut_dirs[1].join("Other.lnk").exists());

    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn failed_uninstaller_stops_before_cleanup() {
    let root = temp_root("failure");
    let env = env_for(&root);
    let install_dir = root.join("ProgramFiles").join("ExampleApp");
    write_file(&install_dir.join("app.exe"), "exe");
    let entry = app(
        "ExampleApp",
        Some(&install_dir),
        Some(info(Some("remove.exe"), "")),
    );
    let mut system = FakeSystem {
        outcomes: VecDeque::from([CommandOutcome {
            success: false,
            stderr: "exit code 5".to_owned(),
        }]),
        ..FakeSystem::default()
    };

    let error = uninstall_in(&entry, &env, &mut system).expect_err("fails");
    assert!(matches!(error, UninstallError::CommandFailed { .. }));
    assert!(error.to_string().contains("exit code 5"));
    assert!(install_dir.exists());
    assert_eq!(system.calls.len(), 1);

    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn appx_package_uses_remove_appx_package_and_keeps_windowsapps_root() {
    let root = temp_root("appx");
    let env = env_for(&root);
    let package_dir = root.join("WindowsApps").join("Example.App_1.0_x64__abc");
    write_file(&package_dir.join("AppxManifest.xml"), "manifest");
    let mut entry = app(
        "Example App",
        Some(&package_dir),
        Some(UninstallInfo {
            key: String::new(),
            product_code: None,
            command: String::new(),
            quiet_command: Some(crate::uninstall::plan::appx_command("Example.App_abc")),
        }),
    );
    entry.source = InstallSource::AppxPackage;
    let mut system = FakeSystem::default();

    let outcome = uninstall_in(&entry, &env, &mut system).expect("uninstall succeeds");
    assert_eq!(system.calls.len(), 1);
    assert_eq!(system.calls[0].0, "powershell.exe");
    assert!(
        system.calls[0]
            .1
            .iter()
            .any(|arg| arg.contains("Remove-AppxPackage"))
    );
    assert_eq!(outcome.kept_paths, Vec::<PathBuf>::new());
    assert!(package_dir.exists());
    assert_eq!(outcome.removed_paths, Vec::<PathBuf>::new());

    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn removes_directory_app_without_uninstaller() {
    let root = temp_root("dir");
    let env = env_for(&root);
    let install_dir = root.join("LocalPrograms").join("Portable");
    write_file(&install_dir.join("portable.exe"), "exe");
    let entry = app("Portable", Some(&install_dir), None);
    let mut system = FakeSystem::default();

    let outcome = uninstall_in(&entry, &env, &mut system).expect("removes dir");
    assert_eq!(outcome.command, None);
    assert_eq!(outcome.removed_paths, [install_dir]);
    assert_eq!(system.calls.len(), 0);

    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn keeps_locations_outside_safe_roots() {
    let root = temp_root("unsafe");
    let env = env_for(&root);
    let install_dir = root.join("Outside").join("App");
    write_file(&install_dir.join("app.exe"), "exe");
    let entry = app("App", Some(&install_dir), None);
    let mut system = FakeSystem::default();

    let outcome = uninstall_in(&entry, &env, &mut system).expect("ends with kept path");
    assert_eq!(outcome.kept_paths.first(), Some(&install_dir));
    assert!(install_dir.exists());
    assert_eq!(outcome.removed_paths, Vec::<PathBuf>::new());

    std::fs::remove_dir_all(root).expect("temp cleans up");
}

#[test]
fn rejects_apps_without_any_uninstall_method() {
    let root = temp_root("unsupported");
    let env = env_for(&root);
    let entry = app("Nothing", None, None);
    let mut system = FakeSystem::default();
    let error = uninstall_in(&entry, &env, &mut system).expect_err("unsupported");
    assert!(matches!(error, UninstallError::Unsupported(ref name) if name == "Nothing"));
    assert_eq!(system.calls.len(), 0);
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
