use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;

use super::{
    GistBackend, GistSyncError, normalize_gist_id, sync_with_backend, sync_with_backend_resolutions,
};
use crate::config::{AppRule, Profile};
use crate::providers::ProviderError;
use crate::sync::{ConflictResolution, ConflictSide};

struct MockGist {
    id: String,
    content: RefCell<Option<String>>,
    reads: RefCell<VecDeque<String>>,
    updates: RefCell<usize>,
    found: bool,
}

impl MockGist {
    fn with(content: &str) -> Self {
        Self {
            id: "gist1".to_owned(),
            content: RefCell::new(Some(content.to_owned())),
            reads: RefCell::new(VecDeque::new()),
            updates: RefCell::new(0),
            found: true,
        }
    }

    fn missing() -> Self {
        Self {
            id: "gist1".to_owned(),
            content: RefCell::new(None),
            reads: RefCell::new(VecDeque::new()),
            updates: RefCell::new(0),
            found: false,
        }
    }
}

impl GistBackend for MockGist {
    fn find_gist(&self) -> Result<Option<String>, ProviderError> {
        Ok(self.found.then(|| self.id.clone()))
    }

    fn get_file(&self, _id: &str) -> Result<String, ProviderError> {
        if let Some(scripted) = self.reads.borrow_mut().pop_front() {
            *self.content.borrow_mut() = Some(scripted.clone());
            return Ok(scripted);
        }
        self.content
            .borrow()
            .clone()
            .ok_or_else(|| ProviderError::Unavailable("missing".to_owned()))
    }

    fn create_gist(&self, content: &str) -> Result<String, ProviderError> {
        *self.content.borrow_mut() = Some(content.to_owned());
        Ok(self.id.clone())
    }

    fn update_file(&self, _id: &str, content: &str) -> Result<(), ProviderError> {
        *self.updates.borrow_mut() += 1;
        *self.content.borrow_mut() = Some(content.to_owned());
        Ok(())
    }

    fn delete_gist(&self, _id: &str) -> Result<(), ProviderError> {
        *self.content.borrow_mut() = None;
        Ok(())
    }
}

fn rule(name: &str, id: &str) -> AppRule {
    AppRule {
        name: name.to_owned(),
        provider: "github".to_owned(),
        id: id.to_owned(),
        pin: None,
        asset: None,
        silent_args: None,
        sha256: None,
        skip: Vec::new(),
        auto: false,
        assets: std::collections::BTreeMap::new(),
        distro: None,
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "chipacabra-gist-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("local")).expect("dirs");
    root
}

#[test]
fn normalizes_gist_ids_and_urls() {
    assert_eq!(normalize_gist_id("abc123"), "abc123");
    assert_eq!(
        normalize_gist_id("https://gist.github.com/user/abc123/"),
        "abc123"
    );
    assert_eq!(normalize_gist_id("abc123?plain=1"), "abc123");
}

#[test]
fn creates_finds_and_updates_gists_without_network() {
    let root = temp_root("create");
    let base = root.join("base");
    let local = root.join("local/apps.toml");
    let mut profile = Profile::default();
    profile.upsert(rule("Krita", "KDE/krita"));
    profile.save(&local).expect("saves");
    let fresh = MockGist::missing();
    let report = sync_with_backend(&local, None, &fresh, &base).expect("creates");
    assert!(report.created);
    assert_eq!(report.gist_id, "gist1");
    assert!(
        fresh
            .content
            .borrow()
            .as_deref()
            .is_some_and(|text| text.contains("Krita"))
    );

    let mock = MockGist::with("");
    let base2 = root.join("base2");
    let report = sync_with_backend(&local, Some("gist1"), &mock, &base2).expect("syncs");
    assert!(!report.created);
    assert_eq!(report.rules, 1);
    assert_eq!(*mock.updates.borrow(), 1);
    let remote = Profile::load(&local).expect("local loads");
    assert_eq!(remote.apps.len(), 1);
    // Second sync has nothing to do and does not patch the Gist again.
    let report = sync_with_backend(&local, Some("gist1"), &mock, &base2).expect("idempotent");
    assert_eq!(report.added + report.updated + report.removed, 0);
    assert_eq!(*mock.updates.borrow(), 1);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn retries_when_the_remote_changed_during_merge() {
    let root = temp_root("retry");
    let base = root.join("base");
    let local = root.join("local/apps.toml");
    let mut local_profile = Profile::default();
    local_profile.upsert(rule("Local", "Owner/local"));
    local_profile.save(&local).expect("saves");
    let mut remote = Profile::default();
    remote.upsert(rule("Remote", "Owner/remote"));
    let remote_text = toml::to_string_pretty(&remote).expect("serializes");
    let mock = MockGist::with(&remote_text);
    // First read returns the initial remote, the optimism check returns a
    // newer revision with another rule; the retry should merge both.
    let mut changed = remote.clone();
    changed.upsert(rule("Concurrent", "Owner/concurrent"));
    mock.reads.borrow_mut().push_back(remote_text);
    mock.reads
        .borrow_mut()
        .push_back(toml::to_string_pretty(&changed).expect("serializes"));
    let report = sync_with_backend(&local, Some("gist1"), &mock, &base).expect("retries");
    assert_eq!(report.rules, 3);
    let merged = Profile::load(&local).expect("loads");
    assert!(merged.apps.iter().any(|rule| rule.name == "Concurrent"));
    assert!(merged.apps.iter().any(|rule| rule.name == "Local"));
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn conflicts_leave_both_profiles_untouched() {
    let root = temp_root("conflict");
    let base = root.join("base");
    let local = root.join("local/apps.toml");
    let mut remote_profile = Profile::default();
    let mut remote_rule = rule("Krita", "KDE/krita");
    remote_rule.pin = Some("2.0".to_owned());
    remote_profile.upsert(remote_rule.clone());
    let remote_text = toml::to_string_pretty(&remote_profile).expect("serializes");
    let mock = MockGist::with(&remote_text);
    // Seed base with the original rule.
    let mut original = rule("Krita", "KDE/krita");
    original.pin = Some("1.0".to_owned());
    let mut base_profile = Profile::default();
    base_profile.upsert(original);
    std::fs::create_dir_all(&base).expect("base dir");
    base_profile
        .save(&base.join("gist1.toml"))
        .expect("base saves");
    let mut local_profile = Profile::default();
    let mut local_rule = rule("Krita", "KDE/krita");
    local_rule.pin = Some("3.0".to_owned());
    local_profile.upsert(local_rule);
    local_profile.save(&local).expect("local saves");
    let error = sync_with_backend(&local, Some("gist1"), &mock, &base).expect_err("conflict");
    assert!(matches!(error, GistSyncError::Conflicts { .. }));
    assert_eq!(*mock.updates.borrow(), 0);
    assert_eq!(
        Profile::load(&local).expect("loads").apps[0].pin.as_deref(),
        Some("3.0")
    );
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn resolutions_apply_the_chosen_side_for_conflicting_rules() {
    let root = temp_root("resolve");
    let base = root.join("base");
    let local = root.join("local/apps.toml");
    let mut base_profile = Profile::default();
    let mut original = rule("Krita", "KDE/krita");
    original.pin = Some("1.0".to_owned());
    base_profile.upsert(original.clone());
    std::fs::create_dir_all(&base).expect("base dir");
    base_profile
        .save(&base.join("gist1.toml"))
        .expect("base saves");
    let mut local_profile = Profile::default();
    let mut local_rule = rule("Krita", "KDE/krita");
    local_rule.pin = Some("3.0".to_owned());
    local_profile.upsert(local_rule);
    local_profile.save(&local).expect("local saves");
    let mut remote_profile = Profile::default();
    let mut remote_rule = rule("Krita", "KDE/krita");
    remote_rule.pin = Some("2.0".to_owned());
    remote_profile.upsert(remote_rule);
    let remote_text = toml::to_string_pretty(&remote_profile).expect("serializes");

    let mock = MockGist::with(&remote_text);
    let local_choice = ConflictResolution {
        name: "Krita".to_owned(),
        provider: "github".to_owned(),
        distro: None,
        side: ConflictSide::Local,
    };
    sync_with_backend_resolutions(
        &local,
        Some("gist1"),
        &mock,
        &base,
        std::slice::from_ref(&local_choice),
    )
    .expect("local resolution syncs");
    assert_eq!(
        Profile::load(&local).expect("loads").apps[0].pin.as_deref(),
        Some("3.0")
    );
    assert!(
        mock.content
            .borrow()
            .as_deref()
            .is_some_and(|text| text.contains("3.0"))
    );

    // A delete/edit conflict resolved toward the Gist restores the rule.
    let deleted_local = root.join("local/deleted.toml");
    Profile::default().save(&deleted_local).expect("saves");
    let mut edited_remote = Profile::default();
    let mut edited = rule("Krita", "KDE/krita");
    edited.pin = Some("4.0".to_owned());
    edited_remote.upsert(edited);
    let edited_text = toml::to_string_pretty(&edited_remote).expect("serializes");
    let mock = MockGist::with(&edited_text);
    let base_again = root.join("base-again");
    std::fs::create_dir_all(&base_again).expect("base dir");
    base_profile
        .save(&base_again.join("gist1.toml"))
        .expect("base saves");
    let remote_choice = ConflictResolution {
        name: "Krita".to_owned(),
        provider: "github".to_owned(),
        distro: None,
        side: ConflictSide::Remote,
    };
    sync_with_backend_resolutions(
        &deleted_local,
        Some("gist1"),
        &mock,
        &base_again,
        &[remote_choice],
    )
    .expect("remote resolution syncs");
    assert_eq!(Profile::load(&deleted_local).expect("loads").apps.len(), 1);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn amnezia_rule_created_on_macos_reaches_windows_through_the_gist() {
    let root = temp_root("amnezia");
    let base_root = root.join("base");
    let mac_path = root.join("local/apps.toml");
    let win_path = root.join("win/apps.toml");
    std::fs::create_dir_all(win_path.parent().expect("parent")).expect("win dir");
    let mut mac = Profile::default();
    let mut mac_rule = rule("AmneziaVPN", "amnezia-vpn/amnezia-client");
    mac_rule
        .assets
        .insert("macos-aarch64".to_owned(), "macos-arm64.dmg".to_owned());
    mac.upsert(mac_rule);
    mac.save(&mac_path).expect("mac saves");
    let mock = MockGist::with("");
    sync_with_backend(&mac_path, Some("gist1"), &mock, &base_root).expect("mac pushes");
    let report = sync_with_backend(&win_path, Some("gist1"), &mock, &root.join("win-base"))
        .expect("windows pulls");
    assert!(report.added >= 1 || report.updated >= 1);
    let loaded = Profile::load(&win_path).expect("loads");
    assert_eq!(loaded.apps.len(), 1);
    assert_eq!(loaded.apps[0].id, "amnezia-vpn/amnezia-client");
    assert_eq!(
        loaded.apps[0]
            .assets
            .get("macos-aarch64")
            .map(String::as_str),
        Some("macos-arm64.dmg")
    );
    std::fs::remove_dir_all(root).expect("cleanup");
}
