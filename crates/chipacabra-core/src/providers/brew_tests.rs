use super::{
    Kind, OutdatedItem, build_updates, compact, failure_detail, parse_outdated, synthesized,
    upgrade_args,
};
use crate::model::{EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};

const SAMPLE: &str = r#"{
    "formulae": [
        {
            "name": "git",
            "installed_versions": ["2.44.0"],
            "current_version": "2.45.0",
            "pinned": false,
            "pinned_version": null
        },
        {
            "name": "pinned-tool",
            "installed_versions": ["1.0"],
            "current_version": "1.1",
            "pinned": true,
            "pinned_version": "1.0"
        }
    ],
    "casks": [
        {
            "name": "google-chrome",
            "installed_versions": ["124.0.6367.60"],
            "current_version": "125.0.6422.60",
            "pinned": false,
            "pinned_version": null
        },
        {
            "name": "firefox",
            "installed_versions": ["126.0"],
            "current_version": "127.0",
            "pinned": true,
            "pinned_version": "126.0"
        }
    ]
}"#;

fn app(name: &str, version: &str) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new(format!("macos-app:/applications/{name}.app")),
        name: name.to_owned(),
        publisher: None,
        version: Some(crate::version::AppVersion::parse(version)),
        reported_versions: ReportedVersions::default(),
        source: InstallSource::MacApplication,
        install: InstallInfo::default(),
        uninstall: None,

        meta: crate::model::AppMeta::default(),
    }
}

#[test]
fn parses_outdated_document() {
    let outdated = parse_outdated(SAMPLE).expect("sample parses");
    assert_eq!(outdated.formulae.len(), 2);
    assert_eq!(outdated.casks.len(), 2);
    assert_eq!(outdated.casks[0].current_version, "125.0.6422.60");
    assert!(outdated.formulae[1].pinned);
    assert!(parse_outdated("not json").is_err());
}

#[test]
fn matches_casks_to_scanned_apps_and_skips_pinned() {
    let apps = [app("Google Chrome", "124.0.6367.60")];
    let updates = build_updates(parse_outdated(SAMPLE).expect("sample parses"), &apps);
    assert_eq!(
        updates
            .iter()
            .map(|update| (update.package.as_str(), update.source.as_deref()))
            .collect::<Vec<_>>(),
        [("google-chrome", Some("cask")), ("git", Some("formula")),]
    );
    let chrome = &updates[0];
    assert_eq!(chrome.app.entry_id.as_str(), apps[0].entry_id.as_str());
    assert_eq!(chrome.app.name, "Google Chrome");
    assert_eq!(chrome.available, "125.0.6422.60");
    let git = &updates[1];
    assert_eq!(git.app.entry_id.as_str(), "brew:formula:git");
    assert_eq!(
        git.app.version.as_ref().map(ToString::to_string),
        Some("2.44.0".to_owned())
    );
}

#[test]
fn compact_matching_ignores_case_and_spacing() {
    assert_eq!(compact("Google Chrome"), compact("google-chrome"));
    assert_eq!(compact("Visual Studio Code"), compact("visual-studio-code"));
    assert_ne!(compact("Firefox"), compact("Firefox Developer Edition"));
}

#[test]
fn keeps_stdout_conflict_details_when_stderr_has_the_error() {
    let detail = failure_detail(
        b"Possible conflicting files are:\n/opt/homebrew/lib/ruby/gems/4.0.0/plugins/rdoc_plugin.rb\n",
        b"Warning: tap is not trusted\nError: Homebrew could not link ruby into /opt/homebrew.\n",
    );
    assert!(detail.contains("Error: Homebrew could not link ruby"));
    assert!(detail.contains("Possible conflicting files are:"));
    assert!(detail.contains("plugins/rdoc_plugin.rb"));
    assert_eq!(failure_detail(b"only stdout", b""), "only stdout");
    assert_eq!(failure_detail(b"", b"only stderr"), "only stderr");
}

#[test]
fn builds_cask_and_formula_upgrade_arguments() {
    assert_eq!(
        upgrade_args("google-chrome", Some("cask")).expect("cask args"),
        ["upgrade", "--cask", "google-chrome"]
    );
    assert_eq!(
        upgrade_args("git", Some("formula")).expect("formula args"),
        ["upgrade", "git"]
    );
    assert_eq!(
        upgrade_args("git", None).expect("default args"),
        ["upgrade", "git"]
    );
    assert!(upgrade_args("x", Some("unknown")).is_err());
}

#[test]
fn synthesizes_missing_formula_entries() {
    let item = OutdatedItem {
        name: "git".to_owned(),
        installed_versions: vec!["2.44.0".to_owned()],
        current_version: "2.45.0".to_owned(),
        pinned: false,
    };
    let entry = synthesized(Kind::Formula, &item);
    assert_eq!(entry.name, "git");
    assert_eq!(entry.entry_id.as_str(), "brew:formula:git");
    assert_eq!(entry.source, InstallSource::PackageManager);
}
