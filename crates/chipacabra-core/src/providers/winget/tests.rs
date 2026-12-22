use super::{
    WingetRow, install_args, is_iso_date, match_inventory, parse_list_names, parse_release_date,
    parse_upgrade_table, synthesized, uninstall_args, upgrade_args,
};
use crate::config::{AppRule, Profile};
use crate::model::{
    AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};

const SAMPLE: &str = "\
Name                                     Id                        Version        Available      Source
-----------------------------------------------------------------------------------------------------------
7-Zip 26.02 (x64)                        7zip.7zip                 26.02          26.06          winget
Happ - Proxy Utility 4.1.1(602)           Happ.Happ                 < 4.1.3        4.8.17         winget
Some  Name With  Spaces                   Vendor.Package            1.0.0.0        2.0.0.0        winget
Google Chrome                             Google.Chrome.EXE         159.0.8154.108 159.0.8154.113 winget
2 package(s) have version numbers that cannot be determined.
";

fn row(name: &str, id: &str, installed: Option<&str>, available: &str) -> WingetRow {
    WingetRow {
        name: name.to_owned(),
        id: id.to_owned(),
        installed: installed.map(str::to_owned),
        available: available.to_owned(),
        source: "winget".to_owned(),
    }
}

#[test]
fn parses_rows_and_skips_noise() {
    let rows = parse_upgrade_table(SAMPLE);
    assert_eq!(
        rows,
        vec![
            row("7-Zip 26.02 (x64)", "7zip.7zip", Some("26.02"), "26.06"),
            row(
                "Happ - Proxy Utility 4.1.1(602)",
                "Happ.Happ",
                Some("4.1.3"),
                "4.8.17"
            ),
            row(
                "Some  Name With  Spaces",
                "Vendor.Package",
                Some("1.0.0.0"),
                "2.0.0.0"
            ),
            row(
                "Google Chrome",
                "Google.Chrome.EXE",
                Some("159.0.8154.108"),
                "159.0.8154.113"
            ),
        ]
    );
}

#[test]
fn matches_rows_to_the_inventory_by_normalized_name() {
    let apps = vec![InstalledApp {
        entry_id: EntryId::new("windows-registry:test"),
        name: "7-Zip 26.02 (x64)".to_owned(),
        publisher: None,
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::WindowsRegistry,
        install: InstallInfo::default(),
        uninstall: None,

        meta: crate::model::AppMeta::default(),
    }];
    let updates = match_inventory(parse_upgrade_table(SAMPLE), &apps);
    assert_eq!(updates[0].app.entry_id.as_str(), "windows-registry:test");
    assert_eq!(updates[1].app.entry_id.as_str(), "winget:happ.happ");
    assert_eq!(updates[1].package, "Happ.Happ");
    assert_eq!(updates[0].source.as_deref(), Some("winget"));
}

#[test]
fn parses_package_names_from_winget_list() {
    let sample = "\
Name                     Id                      Version   Available  Source
------------------------------------------------------------------------------------
7-Zip                    7zip.7zip               26.02     26.06      winget
Krita  (x64)             KDE.Krita               5.2.2                winget
AmneziaVPN               AmneziaVPN.AmneziaVPN   5.1.1.10             winget
Google Chrome            Google.Chrome.EXE       159.0.1   159.0.2 winget
Discord                  ARP\\User\\X64\\Discord    1.0.9275
Some App                 Vendor.SomeApp          1.0
No Package Id            2.0
Microsoft Edge           Microsoft.Edge          130.0                msstore
";
    assert_eq!(
        parse_list_names(sample),
        vec![
            "7-Zip",
            "Krita  (x64)",
            "AmneziaVPN",
            "Google Chrome",
            "Microsoft Edge"
        ]
    );
}

#[test]
fn pinned_winget_packages_are_skipped() {
    let mut profile = Profile::default();
    let rule = |id: &str, pin: Option<&str>| AppRule {
        name: id.to_owned(),
        provider: "winget".to_owned(),
        id: id.to_owned(),
        pin: pin.map(str::to_owned),
        asset: None,
        silent_args: None,
        sha256: None,
        skip: Vec::new(),
        auto: false,
        assets: std::collections::BTreeMap::new(),
        distro: None,
    };
    profile.upsert(rule("7zip.7zip", Some("26.02")));
    profile.upsert(rule("Happ.Happ", None));
    profile.upsert(rule("Vendor.Package", Some("1.0")));
    let provider = super::Winget::new(&profile);
    let rows: Vec<WingetRow> = parse_upgrade_table(SAMPLE)
        .into_iter()
        .filter(|row| provider.allows(&row.id))
        .collect();
    let updates = match_inventory(rows, &[]);
    assert_eq!(
        updates
            .iter()
            .map(|update| update.package.as_str())
            .collect::<Vec<_>>(),
        ["Happ.Happ", "Google.Chrome.EXE"]
    );
}

#[test]
fn skips_roblox_bootstrapper_packages() {
    let profile = Profile::default();
    let provider = super::Winget::new(&profile);
    assert!(!provider.offers("Roblox.Roblox"));
    assert!(!provider.offers("roblox.robloxstudio"));
    assert!(provider.offers("7zip.7zip"));
}

#[test]
fn parses_release_dates_from_winget_show() {
    use super::parse_show_version;

    let output = "\
Version: 1.33.0
  Installer Url: https://example.invalid/zed.exe
  Release Date: 2026-12-16
  Installer Url: https://example.invalid/zed-arm.exe
  Release Date: 2026-12-17
  Release Date: not-a-date
";
    assert_eq!(parse_release_date(output).as_deref(), Some("2026-12-17"));
    assert_eq!(parse_show_version(output).as_deref(), Some("1.33.0"));
    assert_eq!(parse_show_version("Version: Unknown"), None);
    assert_eq!(parse_release_date("Version: 1.0"), None);
    assert!(is_iso_date("2026-12-17"));
    assert!(!is_iso_date("2026-12-1"));
    assert!(!is_iso_date("2026/12/17"));
    assert!(!is_iso_date("2026-12-1x"));
}

#[test]
fn passes_the_source_when_upgrading() {
    let update = AppUpdate {
        app: synthesized(&row("Store App", "9NBLGGH4NNS1", None, "2.0")),
        package: "9NBLGGH4NNS1".to_owned(),
        available: "2.0".to_owned(),
        provider: "winget".to_owned(),
        source: Some("msstore".to_owned()),
        current_released: None,
        available_released: None,
        release_notes: None,
        release_url: None,
        scope: Scope::Host,
    };
    let args = upgrade_args(&update);
    assert!(args.windows(2).any(|pair| pair == ["--source", "msstore"]));
    assert!(args.contains(&"--exact"));

    let mut local = update.clone();
    local.source = None;
    assert!(!upgrade_args(&local).contains(&"--source"));
    let install = install_args(&update, true);
    assert_eq!(install[0], "install");
    assert!(install.contains(&"--force"));
    assert!(install.contains(&"--source"));
    let uninstall = uninstall_args(&update);
    assert_eq!(uninstall[0], "uninstall");
    assert!(uninstall.contains(&"--id"));
    assert!(!uninstall.contains(&"--source"));
    let all = super::uninstall_all_args(&update);
    assert!(all.contains(&"--all-versions"));
}
