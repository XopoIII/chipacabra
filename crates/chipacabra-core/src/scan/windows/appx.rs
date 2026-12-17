//! Windows AppX/MSIX packages registered for the current user.
//!
//! Packages register under the `AppModel` repository in the registry. Each entry
//! points at the package root, whose `AppxManifest.xml` carries the identity,
//! version, publisher and display name. Framework and resource packages are
//! skipped: they are runtimes, not applications.

use std::path::{Path, PathBuf};

use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

use crate::model::{
    EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, UninstallInfo,
};
use crate::scan::normalize;
use crate::uninstall::plan::appx_command;
use crate::version::AppVersion;

/// Registry path holding the per-user package repository.
const REPOSITORY: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";

/// Prefix of every [`EntryId`] produced by this scanner.
const ID_PREFIX: &str = "windows-appx:";

/// Reads every non-framework package registered in the `AppModel` repository.
pub(super) fn installed_apps() -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    for hive in [CURRENT_USER, LOCAL_MACHINE] {
        let Ok(key) = hive.open(REPOSITORY) else {
            continue;
        };
        let Ok(subkeys) = key.keys() else {
            continue;
        };
        let mut names: Vec<String> = subkeys.collect();
        names.sort();
        for subkey in names {
            if let Some(app) = read_package(&key, &subkey) {
                apps.push(app);
            }
        }
    }
    apps
}

/// Builds an application entry from one repository package key.
fn read_package(parent: &Key, package_key: &str) -> Option<InstalledApp> {
    let key = parent.open(package_key).ok()?;
    if flag(&key, "Framework") {
        return None;
    }
    let root = string(&key, "PackageRootFolder").map(PathBuf::from)?;
    let manifest = read_manifest(&root.join("AppxManifest.xml"))?;
    if manifest.framework || manifest.resource {
        return None;
    }

    let repo_display = string(&key, "DisplayName");
    let name = display_name(
        manifest.display_name.as_deref(),
        repo_display.as_deref(),
        &manifest.name,
    );
    let publisher = literal(manifest.publisher_display_name.as_deref())
        .map(str::to_owned)
        .or_else(|| publisher_from_dn(&manifest.publisher));
    let publisher_id = package_key.rsplit('_').next().unwrap_or_default();
    let family = format!("{}_{publisher_id}", manifest.name);
    let command = appx_command(&family);

    Some(InstalledApp {
        entry_id: EntryId::new(format!("{ID_PREFIX}{}", family.to_lowercase())),
        name,
        publisher,
        version: Some(AppVersion::parse(&manifest.version)),
        reported_versions: ReportedVersions {
            installer: Some(manifest.version),
            executable: None,
        },
        source: InstallSource::AppxPackage,
        install: InstallInfo {
            location: Some(root),
            executable: None,
            exe: None,
        },
        uninstall: Some(UninstallInfo {
            key: String::new(),
            product_code: None,
            command: command.clone(),
            quiet_command: Some(command),
        }),

        meta: crate::model::AppMeta::default(),
    })
}

/// Values parsed from one `AppxManifest.xml`.
struct Manifest {
    /// Package identity name, for example `Microsoft.WindowsCalculator`.
    name: String,
    /// Package identity version.
    version: String,
    /// Publisher distinguished name.
    publisher: String,
    /// Literal display name, possibly an unresolved `ms-resource:` reference.
    display_name: Option<String>,
    /// Literal publisher display name.
    publisher_display_name: Option<String>,
    /// Whether this is a framework package.
    framework: bool,
    /// Whether this is a resource-only package.
    resource: bool,
}

/// Reads and parses an `AppxManifest.xml`.
fn read_manifest(path: &Path) -> Option<Manifest> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_manifest(&text)
}

/// Parses the fields of an `AppxManifest.xml` document.
fn parse_manifest(text: &str) -> Option<Manifest> {
    let document = roxmltree::Document::parse(text).ok()?;
    let root = document.root_element();
    if root.tag_name().name() != "Package" {
        return None;
    }
    let identity = root
        .children()
        .find(|node| node.is_element() && node.tag_name().name() == "Identity")?;
    let name = identity.attribute("Name")?.trim();
    let version = identity.attribute("Version")?.trim();
    if name.is_empty() || version.is_empty() {
        return None;
    }
    let properties = root
        .children()
        .find(|node| node.is_element() && node.tag_name().name() == "Properties");
    let property = |key: &str| {
        properties?
            .children()
            .find(|node| node.is_element() && node.tag_name().name() == key)
            .and_then(|node| node.text())
            .map(str::trim)
    };
    let flag = |key: &str| property(key).is_some_and(|value| value.eq_ignore_ascii_case("true"));

    Some(Manifest {
        name: name.to_owned(),
        version: version.to_owned(),
        publisher: identity
            .attribute("Publisher")
            .unwrap_or_default()
            .to_owned(),
        display_name: property("DisplayName").map(str::to_owned),
        publisher_display_name: property("PublisherDisplayName").map(str::to_owned),
        framework: flag("Framework"),
        resource: flag("ResourcePackage"),
    })
}

/// Picks the first literal display name, falling back to the package identity.
fn display_name(manifest: Option<&str>, repository: Option<&str>, identity: &str) -> String {
    literal(manifest)
        .or_else(|| literal(repository))
        .unwrap_or(identity)
        .to_owned()
}

/// A display string that is already human-readable rather than an indirect resource.
fn literal(value: Option<&str>) -> Option<&str> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .filter(|value| !value.starts_with("ms-resource:") && !value.starts_with("@{"))
}

/// Derives a readable publisher from a certificate distinguished name.
fn publisher_from_dn(dn: &str) -> Option<String> {
    dn_field(dn, "O").or_else(|| dn_field(dn, "CN"))
}

/// One field of an X.500 distinguished name.
fn dn_field(dn: &str, field: &str) -> Option<String> {
    dn.split(',')
        .filter_map(|part| part.split_once('='))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case(field))
        .map(|(_, value)| value.trim().trim_matches('"').trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Whether a registry value is a true flag.
fn flag(key: &Key, name: &str) -> bool {
    key.get_u32(name).is_ok_and(|value| value == 1)
        || string(key, name)
            .is_some_and(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true"))
}

/// Reads a non-empty string value.
fn string(key: &Key, name: &str) -> Option<String> {
    key.get_string(name)
        .ok()
        .and_then(|value| normalize::non_empty(&value))
}

#[cfg(test)]
mod tests {
    use super::{dn_field, literal, parse_manifest, publisher_from_dn};

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">
  <Identity Name="Example.App" Publisher="CN=Example Corp, O=Example Corp, C=US" Version="1.2.3.4" />
  <Properties>
    <DisplayName>Example App</DisplayName>
    <PublisherDisplayName>Example Corp</PublisherDisplayName>
  </Properties>
</Package>"#;

    #[test]
    fn parses_identity_and_properties() {
        let manifest = parse_manifest(MANIFEST).expect("manifest parses");
        assert_eq!(manifest.name, "Example.App");
        assert_eq!(manifest.version, "1.2.3.4");
        assert_eq!(manifest.display_name.as_deref(), Some("Example App"));
        assert_eq!(
            manifest.publisher_display_name.as_deref(),
            Some("Example Corp")
        );
        assert!(!manifest.framework);
        assert!(!manifest.resource);
    }

    #[test]
    fn recognizes_framework_and_resource_packages() {
        let framework = MANIFEST.replace(
            "<Properties>",
            "<Properties>\n    <Framework>true</Framework>",
        );
        assert!(parse_manifest(&framework).expect("parses").framework);
        let resource = MANIFEST.replace(
            "<Properties>",
            "<Properties>\n    <ResourcePackage>true</ResourcePackage>",
        );
        assert!(parse_manifest(&resource).expect("parses").resource);
        assert!(parse_manifest("<NotAPackage/>").is_none());
    }

    #[test]
    fn rejects_resource_references_as_display_names() {
        assert_eq!(literal(Some("Example App")), Some("Example App"));
        assert_eq!(literal(Some(" ms-resource:AppName ")), None);
        assert_eq!(
            literal(Some("@{Example.App_1.0.0.0?ms-resource://App/Name}")),
            None
        );
        assert_eq!(literal(Some("   ")), None);
    }

    #[test]
    fn extracts_publisher_from_distinguished_name() {
        assert_eq!(
            publisher_from_dn("CN=Example Corp, O=Example Corp, C=US").as_deref(),
            Some("Example Corp")
        );
        assert_eq!(
            publisher_from_dn(r#"E=dev@example.org, CN="Example Tools""#).as_deref(),
            Some("Example Tools")
        );
        assert_eq!(
            dn_field("CN=Example Corp, O=Example Corp", "O").as_deref(),
            Some("Example Corp")
        );
        assert_eq!(publisher_from_dn(""), None);
    }
}
