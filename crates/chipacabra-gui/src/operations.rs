//! Cooperative resource claims for operations that may run concurrently.
//!
//! The webview never decides safety on its own: every mutating command
//! acquires claims here before doing work, and conflicting claims are refused.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use chipacabra_core::cancel::CancelToken;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Resources reserved by one running operation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ClaimSet {
    /// Update/application keys visible to the webview.
    pub(crate) keys: BTreeSet<String>,
    /// Stable application/product identities (`bundle:...`, `entry:...`).
    pub(crate) identities: BTreeSet<String>,
    /// Normalized filesystem paths touched by the operation.
    pub(crate) paths: BTreeSet<String>,
    /// Shared package managers or system resources.
    pub(crate) providers: BTreeSet<String>,
    /// Exclusive operation that conflicts with every other mutation.
    pub(crate) global: bool,
}

/// Serialisable snapshot of one active operation for the webview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveOperationView {
    /// Operation identifier used for targeted cancellation.
    pub(crate) id: String,
    /// Operation kind (`install`, `uninstall`, `leftover`, `maintenance`, ...).
    pub(crate) kind: String,
    /// Human-readable summary.
    pub(crate) label: String,
    /// Claimed update/application keys.
    pub(crate) keys: Vec<String>,
    /// Claimed application identities.
    pub(crate) identities: Vec<String>,
    /// Claimed normalized paths.
    pub(crate) paths: Vec<String>,
    /// Claimed shared providers/resources.
    pub(crate) providers: Vec<String>,
    /// Whether the operation blocks every other mutation.
    pub(crate) global: bool,
}

#[derive(Debug, Clone)]
struct ActiveOperation {
    id: String,
    kind: String,
    label: String,
    claims: ClaimSet,
    cancel: CancelToken,
}

#[derive(Debug, Default)]
struct RegistryState {
    next_id: u64,
    active: Vec<ActiveOperation>,
}

/// Process-wide registry of active operations and their claims.
#[derive(Debug, Clone, Default)]
pub(crate) struct OperationRegistry {
    inner: Arc<Mutex<RegistryState>>,
}

/// Guard that removes one operation claim when dropped.
#[derive(Debug)]
pub(crate) struct OperationHandle {
    registry: OperationRegistry,
    id: String,
    cancel: CancelToken,
    app: Option<AppHandle>,
}

impl OperationRegistry {
    /// Atomically reserves `claims` or returns a human-readable conflict.
    ///
    /// # Errors
    /// Returns a conflict message when another active operation overlaps.
    pub(crate) fn begin(
        &self,
        kind: &str,
        label: &str,
        claims: ClaimSet,
        app: Option<&AppHandle>,
    ) -> Result<OperationHandle, String> {
        let mut state = self
            .inner
            .lock()
            .map_err(|_| "operation registry is poisoned".to_owned())?;
        if claims.global && !state.active.is_empty() {
            let other = &state.active[0];
            return Err(conflict_message(label, &other.label, "another operation"));
        }
        if kind == "install"
            && let Some(other) = state
                .active
                .iter()
                .find(|operation| operation.kind == "install")
        {
            return Err(conflict_message(
                label,
                &other.label,
                "another update batch",
            ));
        }
        if !claims.global {
            for other in &state.active {
                if other.claims.global {
                    return Err(conflict_message(
                        label,
                        &other.label,
                        "an exclusive operation",
                    ));
                }
                if let Some(resource) = conflicting_resource(&claims, &other.claims) {
                    return Err(conflict_message(label, &other.label, &resource));
                }
            }
        }
        state.next_id = state.next_id.wrapping_add(1);
        let id = format!("op-{}", state.next_id);
        let cancel = CancelToken::new();
        state.active.push(ActiveOperation {
            id: id.clone(),
            kind: kind.to_owned(),
            label: label.to_owned(),
            claims,
            cancel: cancel.clone(),
        });
        let view = Self::views_from(&state);
        drop(state);
        if let Some(app) = app {
            let _ = app.emit("operations-changed", view);
        }
        Ok(OperationHandle {
            registry: self.clone(),
            id,
            cancel,
            app: app.cloned(),
        })
    }

    /// Returns snapshots of every active operation.
    pub(crate) fn active_views(&self) -> Vec<ActiveOperationView> {
        match self.inner.lock() {
            Ok(state) => Self::views_from(&state),
            Err(_) => Vec::new(),
        }
    }

    /// Requests cancellation of one operation by id.
    pub(crate) fn cancel(&self, id: &str) -> bool {
        let Ok(state) = self.inner.lock() else {
            return false;
        };
        if let Some(operation) = state.active.iter().find(|operation| operation.id == id) {
            operation.cancel.request();
            return true;
        }
        false
    }

    /// Requests cancellation of every active operation of `kind`.
    pub(crate) fn cancel_kind(&self, kind: &str) -> bool {
        let Ok(state) = self.inner.lock() else {
            return false;
        };
        let mut cancelled = false;
        for operation in state
            .active
            .iter()
            .filter(|operation| operation.kind == kind)
        {
            operation.cancel.request();
            cancelled = true;
        }
        cancelled
    }

    fn finish(&self, id: &str, app: Option<&AppHandle>) {
        if let Ok(mut state) = self.inner.lock() {
            state.active.retain(|operation| operation.id != id);
            let view = Self::views_from(&state);
            drop(state);
            if let Some(app) = app {
                let _ = app.emit("operations-changed", view);
            }
        }
    }

    fn views_from(state: &RegistryState) -> Vec<ActiveOperationView> {
        state
            .active
            .iter()
            .map(|operation| ActiveOperationView {
                id: operation.id.clone(),
                kind: operation.kind.clone(),
                label: operation.label.clone(),
                keys: operation.claims.keys.iter().cloned().collect(),
                identities: operation.claims.identities.iter().cloned().collect(),
                paths: operation.claims.paths.iter().cloned().collect(),
                providers: operation.claims.providers.iter().cloned().collect(),
                global: operation.claims.global,
            })
            .collect()
    }
}

impl OperationHandle {
    /// Cancellation token observed by this operation only.
    pub(crate) fn token(&self) -> CancelToken {
        self.cancel.clone()
    }
}

impl Drop for OperationHandle {
    fn drop(&mut self) {
        self.registry.finish(&self.id, self.app.as_ref());
    }
}

fn conflict_message(label: &str, other: &str, resource: &str) -> String {
    format!("operation conflict: {label} cannot start while {other} uses {resource}")
}

/// Finds the first overlapping resource between two claim sets.
fn conflicting_resource(left: &ClaimSet, right: &ClaimSet) -> Option<String> {
    if let Some(key) = left.keys.intersection(&right.keys).next() {
        return Some(format!("item {key}"));
    }
    if let Some(identity) = left.identities.intersection(&right.identities).next() {
        return Some(format!("application {identity}"));
    }
    if let Some(provider) = left.providers.intersection(&right.providers).next() {
        return Some(format!("provider {provider}"));
    }
    for left_path in &left.paths {
        if right
            .paths
            .iter()
            .any(|right_path| paths_overlap(left_path, right_path))
        {
            return Some(format!("path {left_path}"));
        }
    }
    None
}

/// Whether two normalized paths are equal or one contains the other.
fn paths_overlap(left: &str, right: &str) -> bool {
    left == right
        || left
            .strip_prefix(right)
            .is_some_and(|rest| rest.starts_with('/'))
        || right
            .strip_prefix(left)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[path = "operations_claims.rs"]
mod claims;
pub(crate) use claims::{
    global_claims, leftover_claims, maintenance_claims, merge, uninstall_claims, update_claims,
};

#[cfg(test)]
#[path = "operations_tests.rs"]
mod tests;
