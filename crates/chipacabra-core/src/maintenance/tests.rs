use super::actions::path_size;
use super::output::truncate_tail;
use super::plan;
use super::run::{RemovalJob, RemovalStats, select_path};
use super::{MaintenanceAction, MaintenancePath};
use std::time::Duration;

fn clear(root: &std::path::Path, older_than: Option<Duration>) -> (usize, u64, Vec<String>) {
    let mut progress = |_event: super::MaintenanceProgress| {};
    let mut job = RemovalJob {
        older_than,
        stats: RemovalStats::default(),
        warnings: Vec::new(),
        total: 2,
        cancelled: false,
        provider: "test",
        action_id: "test",
        progress: &mut progress,
    };
    job.clear(root);
    (job.stats.removed, job.stats.freed, job.warnings)
}

#[test]
fn builds_expected_actions_for_active_sources() {
    let actions = plan(&[
        "brew".to_owned(),
        "gem".to_owned(),
        "github".to_owned(),
        "brew".to_owned(),
    ]);
    let ids: Vec<&str> = actions.iter().map(|action| action.id.as_str()).collect();
    assert!(ids.contains(&"brew.cleanup"));
    assert!(ids.contains(&"brew.autoremove"));
    assert!(ids.contains(&"brew.cache"));
    assert!(ids.contains(&"gem.cleanup"));
    assert!(ids.contains(&"gem.cache"));
    assert!(ids.contains(&"gem.orphans"));
    assert!(ids.contains(&"github.cache"));
    assert_eq!(ids.iter().filter(|id| **id == "brew.cleanup").count(), 1);
}

#[test]
fn skips_unknown_sources() {
    assert_eq!(plan(&["unknown".to_owned()]), Vec::new());
}

#[test]
fn storage_cleanup_includes_temporary_files() {
    let actions = plan(&["storage".to_owned()]);
    let ids: Vec<&str> = actions.iter().map(|action| action.id.as_str()).collect();
    assert!(ids.contains(&"storage.temp"));
    assert!(actions.iter().all(|action| action.provider == "storage"));
}

#[test]
fn age_filtered_actions_expire_after_seven_days() {
    use super::run::older_than_for;
    assert_eq!(
        older_than_for("storage.temp"),
        Some(Duration::from_hours(168))
    );
    assert_eq!(
        older_than_for("storage.user-logs"),
        Some(Duration::from_hours(168))
    );
    assert_eq!(
        older_than_for("chipacabra.logs"),
        Some(Duration::from_hours(168))
    );
    assert_eq!(older_than_for("storage.cargo-targets"), None);
}

#[test]
fn clears_directory_contents_and_reports_size() {
    let root = std::env::temp_dir().join(format!("chipacabra-maintenance-{}", std::process::id()));
    let nested = root.join("nested");
    std::fs::create_dir_all(&nested).expect("temp dir creates");
    std::fs::write(root.join("a.txt"), b"12345").expect("file writes");
    std::fs::write(nested.join("b.txt"), b"678").expect("file writes");
    assert_eq!(path_size(&root), 8);

    let (removed, freed, warnings) = clear(&root, None);
    assert_eq!(freed, 8);
    assert_eq!(removed, 2);
    assert!(!root.exists());
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
fn respects_age_filter_when_clearing_logs() {
    let root =
        std::env::temp_dir().join(format!("chipacabra-maintenance-age-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp dir creates");
    let file = root.join("old.log");
    std::fs::write(&file, b"old").expect("file writes");
    let (removed, _, _) = clear(&root, Some(Duration::from_hours(24)));
    assert!(file.exists());
    assert_eq!(removed, 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn truncates_long_output_from_the_tail() {
    assert_eq!(truncate_tail("abcdef", 4), "…cdef");
    assert_eq!(truncate_tail("abc", 4), "abc");
}

#[test]
fn action_path_details_match_aggregate_size() {
    let root = std::env::temp_dir().join(format!(
        "chipacabra-maintenance-details-{}",
        std::process::id()
    ));
    let first = root.join("first");
    let second = root.join("second");
    std::fs::create_dir_all(&first).expect("first creates");
    std::fs::create_dir_all(&second).expect("second creates");
    std::fs::write(first.join("a"), b"1234").expect("file writes");
    std::fs::write(second.join("b"), b"123456").expect("file writes");
    let action = super::actions::action(
        "test.details",
        "test",
        "cache",
        None,
        vec![first.clone(), second.clone()],
        false,
    );
    assert_eq!(action.path_details.len(), 2);
    assert_eq!(action.path_details[0].size_bytes, 4);
    assert_eq!(action.path_details[1].size_bytes, 6);
    assert_eq!(action.size_bytes, Some(10));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn selecting_one_path_narrows_the_action() {
    let action = MaintenanceAction {
        id: "test.paths".to_owned(),
        provider: "test".to_owned(),
        target: None,
        kind: "cache".to_owned(),
        title_key: "title".to_owned(),
        description_key: "desc".to_owned(),
        command: None,
        paths: vec!["/tmp/a".to_owned(), "/tmp/b".to_owned()],
        path_details: vec![
            MaintenancePath {
                path: "/tmp/a".to_owned(),
                size_bytes: 1,
            },
            MaintenancePath {
                path: "/tmp/b".to_owned(),
                size_bytes: 2,
            },
        ],
        size_bytes: Some(3),
        requires_admin: false,
    };
    let narrowed = select_path(action.clone(), Some("/tmp/b")).expect("path is selected");
    assert_eq!(narrowed.paths, vec!["/tmp/b"]);
    assert_eq!(narrowed.path_details.len(), 1);
    assert_eq!(narrowed.size_bytes, Some(2));
    assert!(select_path(action.clone(), Some("/tmp/missing")).is_err());

    let command_action = MaintenanceAction {
        command: Some("clean --all".to_owned()),
        ..action
    };
    assert!(select_path(command_action, Some("/tmp/a")).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn system_cleanup_uses_supported_log_command_without_simulator_cache() {
    let actions = plan(&["storage".to_owned()]);
    assert!(
        !actions
            .iter()
            .any(|action| action.id == "storage.simulator-caches")
    );
    if let Some(logs) = actions
        .iter()
        .find(|action| action.id == "storage.system-logs")
    {
        assert_eq!(logs.command.as_deref(), Some("/usr/bin/log erase --all"));
        assert!(logs.requires_admin);
    }
}
