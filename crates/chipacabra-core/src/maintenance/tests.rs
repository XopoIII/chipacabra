use super::actions::path_size;
use super::output::truncate_tail;
use super::plan;
use super::run::{RemovalJob, RemovalStats};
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
