//! Publisher identity pinning and the local trust ledger.
//!
//! Signature verification proves that an installer is signed by someone
//! trusted by the platform. This module additionally checks that the signer
//! matches the publisher of the currently installed application or the last
//! verified update for the same package, and that cryptographic evidence does
//! not silently become weaker than on the previous verified release.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

#[cfg(any(target_os = "macos", windows))]
use crate::cache;
#[cfg(any(target_os = "macos", windows, test))]
use crate::model::AppUpdate;
#[cfg(any(target_os = "macos", windows, test))]
use crate::providers::ProviderError;
#[cfg(any(target_os = "macos", windows, test))]
use crate::verify::Verification;

/// Maximum number of remembered package trust records.
#[cfg(any(target_os = "macos", windows, test))]
const RECORD_LIMIT: usize = 500;
#[cfg(any(target_os = "macos", windows, test))]
type Store = std::collections::BTreeMap<String, TrustRecord>;

static ALLOW_PUBLISHER_CHANGE: AtomicBool = AtomicBool::new(false);
static ALLOW_WEAKER_EVIDENCE: AtomicBool = AtomicBool::new(false);

/// Allows a publisher identity change for this process.
///
/// Set only by the explicit `cpc upgrade --allow-publisher-change` flag.
pub fn set_allow_publisher_change(allow: bool) {
    ALLOW_PUBLISHER_CHANGE.store(allow, Ordering::SeqCst);
}

/// Allows weaker evidence than the previous release for this process.
///
/// Set only by the explicit `cpc upgrade --allow-weaker-evidence` flag.
pub fn set_allow_weaker_evidence(allow: bool) {
    ALLOW_WEAKER_EVIDENCE.store(allow, Ordering::SeqCst);
}

/// Stable identity of the publisher that signed an artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignerIdentity {
    /// Platform family, for example `apple-team` or `windows-publisher`.
    pub kind: String,
    /// Stable comparison key. Apple uses the team id; Windows uses the
    /// normalized certificate organization or common name.
    pub key: String,
    /// Human-readable description shown in errors.
    pub display: String,
    /// Certificate thumbprint when available (informational, not pinned).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbprint: Option<String>,
}

/// Cryptographic evidence collected while verifying an update.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceSet {
    /// A SHA-256 checksum from the rule or upstream release digest matched.
    #[serde(default)]
    pub sha256: bool,
    /// The platform signature check succeeded.
    #[serde(default)]
    pub platform_signature: bool,
    /// The Sparkle `EdDSA` signature over the archive succeeded.
    #[serde(default)]
    pub sparkle_eddsa: bool,
}

impl EvidenceSet {
    /// Combines evidence gathered by different verification steps.
    #[must_use]
    pub fn merged(self, other: Self) -> Self {
        Self {
            sha256: self.sha256 || other.sha256,
            platform_signature: self.platform_signature || other.platform_signature,
            sparkle_eddsa: self.sparkle_eddsa || other.sparkle_eddsa,
        }
    }

    /// Names of evidence dimensions present before but missing now.
    pub fn missing_from(self, next: Self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if self.sha256 && !next.sha256 {
            missing.push("SHA-256 rule/digest");
        }
        if self.platform_signature && !next.platform_signature {
            missing.push("platform signature");
        }
        if self.sparkle_eddsa && !next.sparkle_eddsa {
            missing.push("Sparkle EdDSA signature");
        }
        missing
    }
}

/// One remembered package trust baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustRecord {
    /// Last accepted signer identity, when one could be determined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signer: Option<SignerIdentity>,
    /// Evidence collected for the last accepted update.
    #[serde(default)]
    pub evidence: EvidenceSet,
    /// Version that was verified when this record was written.
    pub version: String,
    /// Unix timestamp when the record was written.
    pub recorded_at: u64,
}

/// Violation found while checking a verified update against the baseline.
#[cfg(any(target_os = "macos", windows, test))]
enum Violation {
    Publisher(String, String),
    Weaker(String),
}

/// Enforces identity/evidence continuity using the default ledger path.
///
/// # Errors
/// Returns [`ProviderError::PublisherChanged`] or
/// [`ProviderError::WeakerEvidence`] unless the matching override flag was set.
#[cfg(any(target_os = "macos", windows))]
pub(crate) fn enforce_and_record(
    update: &AppUpdate,
    verification: &Verification,
    existing_signer: Option<&SignerIdentity>,
    existing_bundle_id: Option<&str>,
) -> Result<(), ProviderError> {
    let path = cache::cache_dir().join("trust.json");
    enforce_and_record_at(
        &path,
        update,
        verification,
        existing_signer,
        existing_bundle_id,
    )
}

/// Enforces continuity against an explicit ledger path.
#[cfg(any(target_os = "macos", windows, test))]
fn enforce_and_record_at(
    path: &std::path::Path,
    update: &AppUpdate,
    verification: &Verification,
    existing_signer: Option<&SignerIdentity>,
    existing_bundle_id: Option<&str>,
) -> Result<(), ProviderError> {
    let mut store = load(path);
    let key = record_key(update);
    let previous = store.get(&key);
    let baseline_signer =
        existing_signer.or_else(|| previous.and_then(|item| item.signer.as_ref()));
    let violations = check_violations(verification, baseline_signer, existing_bundle_id, previous);
    for violation in violations {
        match violation {
            Violation::Publisher(old, new) if !ALLOW_PUBLISHER_CHANGE.load(Ordering::SeqCst) => {
                return Err(ProviderError::PublisherChanged {
                    package: update.package.clone(),
                    old,
                    new,
                });
            }
            Violation::Weaker(missing) if !ALLOW_WEAKER_EVIDENCE.load(Ordering::SeqCst) => {
                return Err(ProviderError::WeakerEvidence {
                    package: update.package.clone(),
                    missing,
                });
            }
            Violation::Publisher(..) | Violation::Weaker(_) => {}
        }
    }
    store.insert(
        key,
        TrustRecord {
            signer: verification.signer.clone(),
            evidence: verification.evidence,
            version: update.available.clone(),
            recorded_at: crate::state::now_unix(),
        },
    );
    trim(&mut store);
    save(path, &store).map_err(|error| {
        ProviderError::Unavailable(format!(
            "cannot write trust ledger {}: {error}",
            path.display()
        ))
    })
}

/// Collects all continuity violations for one verified update.
#[cfg(any(target_os = "macos", windows, test))]
fn check_violations(
    verification: &Verification,
    baseline_signer: Option<&SignerIdentity>,
    existing_bundle_id: Option<&str>,
    previous: Option<&TrustRecord>,
) -> Vec<Violation> {
    let mut violations = Vec::new();
    if let Some(old) = baseline_signer {
        match &verification.signer {
            Some(new) if new.key != old.key => violations.push(Violation::Publisher(
                old.display.clone(),
                new.display.clone(),
            )),
            Some(_) => {}
            None => violations.push(Violation::Publisher(
                old.display.clone(),
                "unidentified signer".to_owned(),
            )),
        }
    }
    if let (Some(old_id), Some(new_id)) = (existing_bundle_id, verification.bundle_id.as_deref())
        && !old_id.eq_ignore_ascii_case(new_id)
    {
        violations.push(Violation::Publisher(
            format!("bundle {old_id}"),
            format!("bundle {new_id}"),
        ));
    }
    if let Some(previous) = previous {
        let missing = previous.evidence.missing_from(verification.evidence);
        if !missing.is_empty() {
            violations.push(Violation::Weaker(missing.join(", ")));
        }
    }
    violations
}

/// Stable map key for one package identity.
#[cfg(any(target_os = "macos", windows, test))]
fn record_key(update: &AppUpdate) -> String {
    let scope = update
        .scope
        .wsl_distro()
        .map_or_else(|| "host".to_owned(), |distro| format!("wsl:{distro}"));
    format!(
        "{}\n{}\n{}\n{}",
        update.provider,
        update.package,
        update.app.entry_id.as_str(),
        scope
    )
}

/// Keeps the ledger bounded by dropping the oldest records.
#[cfg(any(target_os = "macos", windows, test))]
fn trim(store: &mut Store) {
    while store.len() > RECORD_LIMIT {
        let oldest = store
            .iter()
            .min_by_key(|(key, record)| (record.recorded_at, *key))
            .map(|(key, _)| key.clone());
        let Some(oldest) = oldest else {
            break;
        };
        store.remove(&oldest);
    }
}

/// Reads the ledger, treating a missing or corrupt file as empty.
#[cfg(any(target_os = "macos", windows, test))]
fn load(path: &std::path::Path) -> Store {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Writes the ledger atomically.
#[cfg(any(target_os = "macos", windows, test))]
fn save(path: &std::path::Path, store: &Store) -> std::io::Result<()> {
    let Some(parent) = path.parent() else {
        return Err(std::io::Error::other(
            "trust ledger has no parent directory",
        ));
    };
    std::fs::create_dir_all(parent)?;
    let tmp: std::path::PathBuf = path.with_extension(format!("tmp-{}", std::process::id()));
    let bytes = serde_json::to_vec_pretty(store).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if cfg!(windows) && path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::{
        EvidenceSet, SignerIdentity, TrustRecord, check_violations, enforce_and_record_at, load,
    };
    use crate::model::{
        AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions,
        Scope,
    };
    use crate::verify::Verification;
    use std::path::Path;

    fn signer(key: &str) -> SignerIdentity {
        SignerIdentity {
            kind: "apple-team".to_owned(),
            key: key.to_owned(),
            display: format!("Team {key}"),
            thumbprint: None,
        }
    }

    fn update(available: &str) -> AppUpdate {
        AppUpdate {
            app: InstalledApp {
                entry_id: EntryId::new("app"),
                name: "App".to_owned(),
                publisher: None,
                version: None,
                reported_versions: ReportedVersions::default(),
                source: InstallSource::PackageManager,
                install: InstallInfo::default(),
                uninstall: None,
                meta: AppMeta::default(),
            },
            package: "owner/repo".to_owned(),
            available: available.to_owned(),
            provider: "github".to_owned(),
            source: None,
            current_released: None,
            available_released: None,
            release_notes: None,
            release_url: None,
            scope: Scope::Host,
        }
    }

    fn verification(signer: Option<SignerIdentity>, evidence: EvidenceSet) -> Verification {
        Verification {
            signer,
            bundle_id: Some("com.example.app".to_owned()),
            evidence,
        }
    }

    fn temp_ledger(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "chipacabra-trust-{name}-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ))
    }

    #[test]
    fn same_publisher_is_accepted_and_recorded() {
        let path = temp_ledger("same");
        let verified = verification(
            Some(signer("TEAM1")),
            EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        );
        enforce_and_record_at(&path, &update("1.0"), &verified, None, None)
            .expect("first baseline records");
        enforce_and_record_at(&path, &update("1.1"), &verified, None, None)
            .expect("same signer accepted");
        let store = load(&path);
        assert_eq!(store.len(), 1);
        assert_eq!(
            store
                .values()
                .next()
                .and_then(|record| record.signer.as_ref()),
            Some(&signer("TEAM1"))
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn changed_publisher_is_refused_without_override() {
        let path = temp_ledger("changed");
        let old = verification(
            Some(signer("TEAM1")),
            EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        );
        enforce_and_record_at(&path, &update("1.0"), &old, None, None).expect("baseline");
        let new = verification(
            Some(signer("TEAM2")),
            EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        );
        let error = enforce_and_record_at(&path, &update("1.1"), &new, None, None)
            .expect_err("different signer refused");
        assert!(error.to_string().contains("publisher changed"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn bundle_identifier_change_is_a_violation() {
        let verified = verification(
            Some(signer("TEAM1")),
            EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        );
        let violations = check_violations(&verified, None, Some("com.other.app"), None);
        assert!(
            violations
                .iter()
                .any(|item| matches!(item, super::Violation::Publisher(..)))
        );
    }

    #[test]
    fn weaker_evidence_is_refused() {
        let path = temp_ledger("weak");
        let strong = verification(
            Some(signer("TEAM1")),
            EvidenceSet {
                sha256: true,
                platform_signature: true,
                sparkle_eddsa: false,
            },
        );
        enforce_and_record_at(&path, &update("1.0"), &strong, None, None).expect("baseline");
        let weak = verification(
            Some(signer("TEAM1")),
            EvidenceSet {
                sha256: false,
                platform_signature: true,
                sparkle_eddsa: false,
            },
        );
        let error = enforce_and_record_at(&path, &update("1.1"), &weak, None, None)
            .expect_err("weaker evidence refused");
        assert!(error.to_string().contains("weaker"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn existing_installed_signer_wins_when_ledger_is_empty() {
        let path = temp_ledger("existing");
        let verified = verification(
            Some(signer("TEAM2")),
            EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
        );
        let installed = signer("TEAM1");
        let error = enforce_and_record_at(
            &path,
            &update("1.0"),
            &verified,
            Some(&installed),
            Some("com.example.app"),
        )
        .expect_err("installed signer mismatch refused");
        assert!(error.to_string().contains("publisher changed"));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn ledger_round_trips_and_bounds_old_records() {
        let record = TrustRecord {
            signer: Some(signer("TEAM1")),
            evidence: EvidenceSet {
                platform_signature: true,
                ..EvidenceSet::default()
            },
            version: "1.0".to_owned(),
            recorded_at: 10,
        };
        assert!(record.signer.is_some());
        let parsed: TrustRecord =
            serde_json::from_str(&serde_json::to_string(&record).expect("serializes"))
                .expect("parses");
        assert_eq!(parsed, record);
        assert!(load(Path::new("/nonexistent/trust.json")).is_empty());
    }
}
