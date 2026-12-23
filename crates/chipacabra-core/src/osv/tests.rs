use super::{
    AdvisoryRef, CacheEntry, PackageTarget, cache_key, compare_advisories, load_cache,
    normalize_pypi, osv_ecosystem, save_cache,
};
use std::collections::BTreeMap;

#[test]
fn maps_supported_ecosystems_and_normalizes_pypi() {
    assert_eq!(osv_ecosystem("npm"), Some("npm"));
    assert_eq!(osv_ecosystem("cargo"), Some("crates.io"));
    assert_eq!(osv_ecosystem("pip"), Some("PyPI"));
    assert_eq!(osv_ecosystem("pipx"), Some("PyPI"));
    assert_eq!(osv_ecosystem("gem"), Some("RubyGems"));
    assert_eq!(osv_ecosystem("go"), Some("Go"));
    assert_eq!(osv_ecosystem("winget"), None);
    assert_eq!(normalize_pypi("Fox_Dot.Name"), "fox-dot-name");
    assert_eq!(normalize_pypi("foo..bar_"), "foo-bar");
}

#[test]
fn compares_advisory_sets_and_flags_security_fixes() {
    let a = AdvisoryRef {
        id: "GHSA-old".to_owned(),
        modified: None,
    };
    let b = AdvisoryRef {
        id: "GHSA-same".to_owned(),
        modified: Some("x".to_owned()),
    };
    let c = AdvisoryRef {
        id: "GHSA-new".to_owned(),
        modified: None,
    };
    let fixed = compare_advisories(&[a.clone(), b.clone()], std::slice::from_ref(&b), 10);
    assert_eq!(fixed.fixes, vec![a]);
    assert_eq!(fixed.remaining, vec![b.clone()]);
    assert_eq!(fixed.introduced, Vec::<AdvisoryRef>::new());
    assert!(fixed.is_security_fix());
    let introduced = compare_advisories(&[], std::slice::from_ref(&c), 10);
    assert_eq!(introduced.introduced, vec![c]);
    assert!(!introduced.is_security_fix());
    let both = compare_advisories(std::slice::from_ref(&b), std::slice::from_ref(&b), 10);
    assert!(!both.is_empty());
    assert!(!both.is_security_fix());
}

#[test]
fn cache_round_trips_and_handles_corruption() {
    let root = std::env::temp_dir().join(format!("chipacabra-osv-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let path = root.join("osv.json");
    let target = PackageTarget {
        ecosystem: "PyPI",
        name: "requests".to_owned(),
    };
    let mut cache = BTreeMap::new();
    cache.insert(
        cache_key(&target, "2.30.0"),
        CacheEntry {
            ids: vec![AdvisoryRef {
                id: "PYSEC-1".to_owned(),
                modified: None,
            }],
            checked_at: 42,
        },
    );
    save_cache(&path, &cache).expect("cache saves");
    let loaded = load_cache(&path);
    assert_eq!(loaded.len(), 1);
    assert_eq!(
        loaded
            .values()
            .next()
            .and_then(|entry| entry.ids.first())
            .map(|item| item.id.as_str()),
        Some("PYSEC-1")
    );
    std::fs::write(&path, "not json").expect("writes corrupt cache");
    assert!(load_cache(&path).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
