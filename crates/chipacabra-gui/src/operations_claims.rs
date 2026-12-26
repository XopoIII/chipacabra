//! Resource claim extraction for updates, uninstalls and cleanup actions.

use std::path::{Path, PathBuf};

use chipacabra_core::leftovers::LeftoverKind;
use chipacabra_core::model::{AppUpdate, InstalledApp, UpdateOrigin};

use super::ClaimSet;

/// Normalizes a path for overlap checks, resolving symlinks when possible.
pub(crate) fn normalize_path(path: &Path) -> String {
    let lexical = lexical_normalize(path);
    let resolved = if lexical.exists() {
        std::fs::canonicalize(&lexical).unwrap_or(lexical)
    } else {
        resolve_existing_ancestor(&lexical)
    };
    let mut text = resolved.to_string_lossy().replace('\\', "/");
    while text.len() > 1 && text.ends_with('/') {
        text.pop();
    }
    if cfg!(windows) {
        text = text.to_ascii_lowercase();
    }
    text
}

fn lexical_normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !result.pop() {
                    result.push(component.as_os_str());
                }
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

fn resolve_existing_ancestor(path: &Path) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return canonical;
    }
    let mut tail = Vec::new();
    let mut cursor = path.to_path_buf();
    while !cursor.exists() {
        let Some(name) = cursor.file_name().map(std::ffi::OsStr::to_os_string) else {
            break;
        };
        tail.push(name);
        if !cursor.pop() {
            break;
        }
    }
    let mut base = std::fs::canonicalize(&cursor).unwrap_or(cursor);
    for part in tail.iter().rev() {
        base.push(part);
    }
    base
}

/// Merges another claim set into one batch reservation.
pub(crate) fn merge(into: &mut ClaimSet, other: ClaimSet) {
    into.keys.extend(other.keys);
    into.identities.extend(other.identities);
    into.paths.extend(other.paths);
    into.providers.extend(other.providers);
    into.global |= other.global;
}

fn add_path(claims: &mut ClaimSet, path: &Path) {
    if path.as_os_str().is_empty() {
        return;
    }
    let normalized = normalize_path(path);
    if !normalized.is_empty() {
        claims.paths.insert(normalized);
    }
}

fn canonical_provider(provider: &str) -> &str {
    match provider {
        "flatpak-runtime" => "flatpak",
        other => other,
    }
}

fn provider_resource(provider: &str, scope: &chipacabra_core::model::Scope) -> String {
    if let Some(distro) = scope.wsl_distro() {
        return format!("wsl:{distro}");
    }
    canonical_provider(provider).to_owned()
}

fn add_app_claims(claims: &mut ClaimSet, app: &InstalledApp) {
    let entry = app.entry_id.as_str().to_lowercase();
    claims.identities.insert(format!("entry:{entry}"));
    if let Some(bundle) = app.meta.bundle_id.as_deref() {
        claims
            .identities
            .insert(format!("bundle:{}", bundle.to_ascii_lowercase()));
    }
    if let Some(cask) = app.meta.cask_token.as_deref() {
        claims
            .identities
            .insert(format!("cask:{}", cask.to_ascii_lowercase()));
    }
    if let Some(formula) = app.meta.formula.as_deref() {
        claims
            .identities
            .insert(format!("formula:{}", formula.to_ascii_lowercase()));
    }
    if let Some(package) = app.meta.ecosystem_package.as_deref() {
        let target = app.meta.ecosystem_target.as_deref().unwrap_or("");
        claims.identities.insert(format!(
            "eco:{}:{}:{}",
            app.meta.ecosystem.as_deref().unwrap_or(""),
            package.to_ascii_lowercase(),
            target.to_ascii_lowercase()
        ));
    }
    for (label, value) in [
        ("scoop", app.meta.scoop_package.as_deref()),
        ("choco", app.meta.chocolatey_package.as_deref()),
        ("macports", app.meta.macports_port.as_deref()),
        ("flatpak", app.meta.flatpak_id.as_deref()),
        ("snap", app.meta.snap_name.as_deref()),
        ("linux-pkg", app.meta.linux_package.as_deref()),
    ] {
        if let Some(value) = value {
            claims
                .identities
                .insert(format!("{label}:{}", value.to_ascii_lowercase()));
        }
    }
    if let Some(uninstall) = &app.uninstall {
        claims
            .identities
            .insert(format!("uninstall:{}", uninstall.key.to_ascii_lowercase()));
    }
    for path in [
        app.install.location.as_deref(),
        app.install.executable.as_deref(),
        app.meta.bundle_path.as_deref(),
        app.meta.desktop_file.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        add_path(claims, path);
    }
}

fn claims_for_update(update: &AppUpdate) -> ClaimSet {
    let mut claims = ClaimSet::default();
    claims.keys.insert(crate::update_key(update));
    add_app_claims(&mut claims, &update.app);
    claims
        .providers
        .insert(provider_resource(&update.provider, &update.scope));
    if update.origin() == UpdateOrigin::System {
        claims.global = true;
    }
    claims
}

/// Claims for one update install batch (all queued items reserved up front).
pub(crate) fn update_claims(updates: &[AppUpdate]) -> ClaimSet {
    let mut claims = ClaimSet::default();
    for update in updates {
        merge(&mut claims, claims_for_update(update));
    }
    claims
}

/// Claims for one uninstall target and the webview key that selected it.
pub(crate) fn uninstall_claims(update: &AppUpdate, key: &str) -> ClaimSet {
    let mut claims = claims_for_update(update);
    claims.keys.insert(key.to_owned());
    claims
        .identities
        .insert(format!("key:{}", key.to_ascii_lowercase()));
    claims
}

/// Claims for one or more leftover cleanup targets.
pub(crate) fn leftover_claims(ids: &[String]) -> ClaimSet {
    let leftovers = chipacabra_app::cleanup::plan_leftovers();
    let mut claims = ClaimSet::default();
    for id in ids {
        claims.identities.insert(format!("leftover:{id}"));
        if let Some(item) = leftovers.iter().find(|item| item.id == *id) {
            if item.kind == LeftoverKind::OrphanedApp {
                claims.identities.insert(format!("entry:{id}"));
            }
            if let Some(path) = item.path.as_deref() {
                add_path(&mut claims, path);
            }
        }
        if let Some(rest) = id.strip_prefix("wsl:") {
            if let Some(distro) = rest.split(':').next() {
                claims.providers.insert(format!("wsl:{distro}"));
            }
        } else if id.starts_with("linux:") {
            claims.providers.insert("linux".to_owned());
        }
    }
    claims
}

/// Claims for one maintenance action (provider manager lock or explicit path).
pub(crate) fn maintenance_claims(
    provider: &str,
    action_id: &str,
    selected_path: Option<&str>,
) -> ClaimSet {
    let provider = provider.trim().to_ascii_lowercase();
    let mut claims = ClaimSet::default();
    if matches!(provider.as_str(), "storage" | "chipacabra") {
        claims.global = true;
        return claims;
    }
    if provider == "wsl" {
        let distro = action_id.split(':').nth(1).unwrap_or_default();
        claims.providers.insert(format!("wsl:{distro}"));
    } else {
        claims
            .providers
            .insert(canonical_provider(&provider).to_owned());
        if let Some(action) = chipacabra_core::maintenance::plan(std::slice::from_ref(&provider))
            .into_iter()
            .find(|action| action.id == action_id)
        {
            for path in &action.paths {
                add_path(&mut claims, Path::new(path));
            }
        }
    }
    if let Some(path) = selected_path {
        add_path(&mut claims, Path::new(path));
    }
    claims
}

/// Claims for a global operation such as self-update or quarantine undo.
pub(crate) fn global_claims() -> ClaimSet {
    ClaimSet {
        global: true,
        ..ClaimSet::default()
    }
}
