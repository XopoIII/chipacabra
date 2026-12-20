use super::{RepoCandidate, pick, rank, score, search_query};
use crate::model::{EntryId, ExeMeta, InstallInfo, InstallSource, InstalledApp, ReportedVersions};

fn app(name: &str, publisher: Option<&str>, exe: Option<&str>) -> InstalledApp {
    InstalledApp {
        entry_id: EntryId::new("test"),
        name: name.to_owned(),
        publisher: publisher.map(str::to_owned),
        version: None,
        reported_versions: ReportedVersions::default(),
        source: InstallSource::WindowsRegistry,
        install: InstallInfo {
            location: None,
            executable: exe.map(std::path::PathBuf::from),
            exe: None,
        },
        uninstall: None,

        meta: crate::model::AppMeta::default(),
    }
}

fn candidate(repo: &str, stars: u64) -> RepoCandidate {
    RepoCandidate {
        full_name: repo.to_owned(),
        description: None,
        stars,
        archived: false,
        fork: false,
        language: None,
        pushed_at: None,
        updated_at: None,
        html_url: None,
    }
}

#[test]
fn exact_name_wins_automatically() {
    let krita = app(
        "Krita",
        Some("KDE e.V."),
        Some(r"C:\Program Files\Krita (x64)\bin\krita.exe"),
    );
    let ranked = rank(
        &krita,
        &[
            candidate("KDE/krita", 100),
            candidate("someone/critique", 9000),
            candidate("other/krita-plugins", 50),
        ],
    );
    let best = pick(&ranked).expect("a confident match exists");
    assert_eq!(best.candidate.full_name, "KDE/krita");
    assert!(best.score >= 60);
}

#[test]
fn archived_and_forked_repositories_are_penalized() {
    let app = app("Example", None, None);
    let mut archived = candidate("owner/example", 10);
    archived.archived = true;
    let mut fork = candidate("owner/example", 10);
    fork.fork = true;
    assert_eq!(score(&app, &archived), 0);
    assert_eq!(score(&app, &fork), 45);
}

#[test]
fn ambiguous_candidates_are_not_picked() {
    let app = app("Tool", None, None);
    let ranked = rank(&app, &[candidate("a/tool", 5), candidate("b/tool", 5)]);
    assert_eq!(ranked.len(), 2);
    assert!(pick(&ranked).is_none());
}

#[test]
fn uses_publisher_and_description_signals() {
    let app = app(
        "Visual Studio Code",
        Some("Microsoft Corporation"),
        Some(r"C:\Program Files\Microsoft VS Code\Code.exe"),
    );
    let mut repo = candidate("microsoft/vscode", 1000);
    repo.description = Some("Visual Studio Code".to_owned());
    assert!(score(&app, &repo) >= 55);
}

#[test]
fn executable_metadata_expands_the_name_set() {
    let mut krita = app("Krita", None, None);
    krita.install.exe = Some(ExeMeta {
        product_name: Some("Krita (x64)".to_owned()),
        company_name: Some("KDE e.V.".to_owned()),
        ..ExeMeta::default()
    });
    let ranked = rank(&krita, &[candidate("KDE/krita", 10)]);
    assert_eq!(
        pick(&ranked).map(|m| m.candidate.full_name.as_str()),
        Some("KDE/krita")
    );
}

#[test]
fn builds_a_search_query_from_the_normalized_name() {
    let app = app("7-Zip (x64)", None, None);
    assert_eq!(search_query(&app), "7-zip in:name,description");
}

#[test]
fn expands_camel_case_names_into_extra_queries() {
    let app = app("AmneziaVPN", Some("Amnezia"), None);
    let queries = super::search_queries(&app);
    assert_eq!(queries[0], "amneziavpn in:name,description");
    assert!(queries.contains(&"amnezia vpn in:name,description".to_owned()));
    assert!(queries.contains(&"amnezia in:name".to_owned()));
}

#[test]
fn amnezia_vpn_matches_the_org_repository_above_unrelated_tools() {
    let app = app("AmneziaVPN", Some("Amnezia"), None);
    let mut client = candidate("amnezia-vpn/amnezia-client", 5000);
    client.description = Some("Amnezia VPN client for desktop and mobile".to_owned());
    let mut docker = candidate("nokitakaze/AmneziaVPNDockerServer", 82);
    docker.description = Some("Docker image for the Amnezia VPN self-hosted server".to_owned());
    let ranked = rank(&app, &[docker, client]);
    assert_eq!(ranked[0].candidate.full_name, "amnezia-vpn/amnezia-client");
    assert!(pick(&ranked).is_some());
}
