//! Microsoft Store catalog lookups for explicit `msstore` profile rules.
//!
//! `winget show --source msstore` reports `Version: Unknown` for most Store
//! products, so explicit rules resolve the newest compatible package through
//! the public Store display catalog instead.

#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::time::Duration;

use serde::Deserialize;

#[cfg(windows)]
use crate::cache::{self, HttpCacheEntry};
use crate::config::platform_arch;
use crate::model::InstalledApp;
#[cfg(windows)]
use crate::providers::ProviderError;
use crate::version::AppVersion;

/// Timeout for one catalog request.
#[cfg(windows)]
const TIMEOUT: Duration = Duration::from_secs(30);

/// Cached Microsoft Store display catalog client.
#[cfg(windows)]
#[derive(Debug)]
pub(super) struct StoreCatalog {
    agent: ureq::Agent,
    cache_dir: PathBuf,
}

#[cfg(windows)]
impl StoreCatalog {
    /// Creates a catalog client caching product responses under `cache_dir`.
    pub(super) fn new(cache_dir: PathBuf) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            cache_dir,
        }
    }

    /// Looks up one Store product by product id.
    pub(super) fn lookup(&self, product_id: &str) -> Result<Option<StoreProduct>, ProviderError> {
        if !valid_product_id(product_id) {
            return Ok(None);
        }
        let body = self.fetch(product_id)?;
        parse_product(&body)
            .map_err(|error| ProviderError::Unavailable(format!("msstore {product_id}: {error}")))
    }

    /// Fetches the product JSON, revalidating a cached body with `ETag`.
    fn fetch(&self, product_id: &str) -> Result<String, ProviderError> {
        let cache_path = self
            .cache_dir
            .join("msstore")
            .join(format!("{}.json", product_id.to_ascii_lowercase()));
        let cached = cache::load(&cache_path);
        let mut request = self
            .agent
            .get(format!(
                "https://displaycatalog.mp.microsoft.com/v7.0/products/{product_id}"
            ))
            .query("market", "US")
            .query("languages", "en-US")
            .header("User-Agent", "chipacabra");
        if let Some(etag) = cached.as_ref().and_then(|entry| entry.etag.as_deref()) {
            request = request.header("If-None-Match", etag);
        }
        match request.call() {
            Ok(response) => {
                if response.status() == ureq::http::StatusCode::NOT_MODIFIED {
                    return cached.map(|entry| entry.body).ok_or_else(|| {
                        ProviderError::Unavailable(format!(
                            "msstore {product_id}: 304 without a cached body"
                        ))
                    });
                }
                let mut response = response;
                let etag = response
                    .headers()
                    .get("etag")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let body = response.body_mut().read_to_string().map_err(|error| {
                    ProviderError::Unavailable(format!("msstore {product_id}: {error}"))
                })?;
                let _ = cache::store(
                    &cache_path,
                    &HttpCacheEntry {
                        etag,
                        body: body.clone(),
                    },
                );
                Ok(body)
            }
            Err(error) => Err(ProviderError::Unavailable(format!(
                "msstore {product_id}: {error}"
            ))),
        }
    }
}

/// A Store product reduced to the package versions it publishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StoreProduct {
    /// Product-level package family name, when the catalog reports one.
    pub(super) family: Option<String>,
    /// Packages available in the product.
    pub(super) packages: Vec<StorePackage>,
}

/// One package version in a Store product.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StorePackage {
    /// Package family name, for example `Vendor.App_abc123`.
    pub(super) family: String,
    /// Package version, for example `1.2.3.0`.
    pub(super) version: String,
    /// Package architecture (`x64`, `x86`, `arm64` or `neutral`).
    pub(super) arch: String,
    /// Release notes of the SKU containing this package.
    pub(super) release_notes: Option<String>,
    /// Last update date of the SKU, as `YYYY-MM-DD`.
    pub(super) release_date: Option<String>,
}

/// Whether a Store product id contains only safe identifier characters.
#[cfg(windows)]
fn valid_product_id(product_id: &str) -> bool {
    !product_id.is_empty()
        && product_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
}

/// Parses a display catalog response for one product.
pub(super) fn parse_product(body: &str) -> Result<Option<StoreProduct>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Response {
        #[serde(rename = "Product")]
        product: Option<Product>,
    }
    #[derive(Deserialize)]
    struct Product {
        #[serde(rename = "Properties", default)]
        properties: Properties,
        #[serde(rename = "DisplaySkuAvailabilities", default)]
        skus: Vec<SkuAvailability>,
    }
    #[derive(Default, Deserialize)]
    struct Properties {
        #[serde(rename = "PackageFamilyName", default)]
        package_family_name: Option<String>,
    }
    #[derive(Deserialize)]
    struct SkuAvailability {
        #[serde(rename = "Sku", default)]
        sku: Sku,
    }
    #[derive(Default, Deserialize)]
    struct Sku {
        #[serde(rename = "Properties", default)]
        properties: SkuProperties,
        #[serde(rename = "LocalizedProperties", default)]
        localized: Vec<SkuLocalized>,
    }
    #[derive(Default, Deserialize)]
    struct SkuProperties {
        #[serde(rename = "Packages", default)]
        packages: Vec<CatalogPackage>,
        #[serde(rename = "LastUpdateDate", default)]
        last_update_date: Option<String>,
    }
    #[derive(Deserialize)]
    struct CatalogPackage {
        #[serde(rename = "PackageFullName", default)]
        full_name: Option<String>,
    }
    #[derive(Deserialize)]
    struct SkuLocalized {
        #[serde(rename = "ReleaseNotes", default)]
        release_notes: Option<String>,
    }

    let response: Response = serde_json::from_str(body)?;
    let Some(product) = response.product else {
        return Ok(None);
    };
    let mut packages = Vec::new();
    for availability in product.skus {
        let release_notes = availability.sku.localized.iter().find_map(|localized| {
            localized
                .release_notes
                .as_deref()
                .map(str::trim)
                .filter(|notes| !notes.is_empty())
                .map(str::to_owned)
        });
        let release_date = availability
            .sku
            .properties
            .last_update_date
            .as_deref()
            .and_then(release_date);
        for package in availability.sku.properties.packages {
            let Some(full_name) = package.full_name.as_deref() else {
                continue;
            };
            let Some(parsed) = parse_package_full_name(full_name) else {
                continue;
            };
            packages.push(StorePackage {
                family: parsed.family,
                version: parsed.version,
                arch: parsed.arch,
                release_notes: release_notes.clone(),
                release_date: release_date.clone(),
            });
        }
    }
    packages.sort_by(|left, right| {
        left.family
            .cmp(&right.family)
            .then_with(|| left.version.cmp(&right.version))
            .then_with(|| left.arch.cmp(&right.arch))
    });
    packages.dedup_by(|left, right| {
        left.family == right.family && left.version == right.version && left.arch == right.arch
    });
    Ok(Some(StoreProduct {
        family: product.properties.package_family_name,
        packages,
    }))
}

/// Parsed fields of a package full name.
struct ParsedPackage {
    family: String,
    version: String,
    arch: String,
}

/// Parses `Name_Version_Arch_ResourceId_PublisherId`.
fn parse_package_full_name(full_name: &str) -> Option<ParsedPackage> {
    let parts: Vec<&str> = full_name.split('_').collect();
    if parts.len() < 5 {
        return None;
    }
    let name = parts[0].trim();
    let version = parts[1].trim();
    let arch = parts[2].trim();
    let publisher = parts[parts.len() - 1].trim();
    let valid_version = version.starts_with(|character: char| character.is_ascii_digit())
        && version
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.');
    if name.is_empty() || publisher.is_empty() || !valid_version {
        return None;
    }
    Some(ParsedPackage {
        family: format!("{name}_{publisher}"),
        version: version.to_owned(),
        arch: arch.to_ascii_lowercase(),
    })
}

/// Extracts the `YYYY-MM-DD` part of an ISO timestamp.
fn release_date(stamp: &str) -> Option<String> {
    let date = stamp.get(..10)?;
    let bytes = date.as_bytes();
    let valid = bytes.len() == 10
        && bytes.get(4) == Some(&b'-')
        && bytes.get(7) == Some(&b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit());
    valid.then(|| date.to_owned())
}

/// Picks the newest compatible Store package for an installed application.
pub(super) fn select_package<'a>(
    product: &'a StoreProduct,
    app: &InstalledApp,
) -> Option<&'a StorePackage> {
    let installed_family = app
        .entry_id
        .as_str()
        .strip_prefix("windows-appx:")
        .map(str::to_ascii_lowercase);
    let installed_version = app.version.as_ref();
    let installed_major = installed_version.and_then(|version| version_major(version.as_str()));

    let compatible: Vec<&StorePackage> = product
        .packages
        .iter()
        .filter(|package| arch_compatible(&package.arch))
        .filter(|package| {
            if let Some(family) = &installed_family {
                package.family.eq_ignore_ascii_case(family)
            } else if let Some(product_family) = &product.family {
                package.family.eq_ignore_ascii_case(product_family)
            } else {
                true
            }
        })
        .collect();
    let same_major: Vec<&StorePackage> = compatible
        .iter()
        .copied()
        .filter(|package| {
            installed_major.is_some() && version_major(&package.version) == installed_major
        })
        .collect();
    let candidates = if same_major.is_empty() {
        compatible
    } else {
        same_major
    };
    candidates.into_iter().max_by(|left, right| {
        AppVersion::parse(&left.version)
            .cmp(&AppVersion::parse(&right.version))
            .then_with(|| arch_rank(&right.arch).cmp(&arch_rank(&left.arch)))
    })
}

/// Numeric first segment of a version string.
fn version_major(version: &str) -> Option<&str> {
    version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .next()
        .filter(|major| !major.is_empty())
}

/// Whether a package architecture can run on this machine.
fn arch_compatible(arch: &str) -> bool {
    match platform_arch() {
        "x86_64" => matches!(arch, "x64" | "x86" | "neutral" | "~" | ""),
        "aarch64" => matches!(arch, "arm64" | "arm" | "neutral" | "~" | ""),
        "x86" => matches!(arch, "x86" | "neutral" | "~" | ""),
        _ => true,
    }
}

/// Lower is better when two packages have the same version.
fn arch_rank(arch: &str) -> u8 {
    match arch {
        "x64" | "arm64" => 0,
        "x86" | "arm" => 1,
        "neutral" | "~" | "" => 2,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::{StorePackage, parse_package_full_name, parse_product, select_package};
    use crate::model::{EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions};
    use crate::version::AppVersion;

    const PRODUCT: &str = r#"{
      "Product": {
        "ProductId": "9P2B8MCSVPLN",
        "Properties": { "PackageFamilyName": "Vendor.App_abc123" },
        "DisplaySkuAvailabilities": [{
          "Sku": {
            "Properties": {
              "LastUpdateDate": "2026-12-20T01:01:27.0000000Z",
              "Packages": [
                { "PackageFullName": "Vendor.App_1.54.399.0_neutral_~_abc123" },
                { "PackageFullName": "Vendor.App_2.54.400.0_neutral_~_abc123" }
              ]
            },
            "LocalizedProperties": [{ "ReleaseNotes": "  Fixed audio routing.  " }]
          }
        }]
      }
    }"#;

    fn app(entry_id: &str, version: &str, source: InstallSource) -> InstalledApp {
        InstalledApp {
            entry_id: EntryId::new(entry_id),
            name: "Vendor App".to_owned(),
            publisher: None,
            version: Some(AppVersion::parse(version)),
            reported_versions: ReportedVersions::default(),
            source,
            install: InstallInfo::default(),
            uninstall: None,
            meta: crate::model::AppMeta::default(),
        }
    }

    #[test]
    fn parses_package_full_names() {
        let parsed = parse_package_full_name("Vendor.App_1.2.3.0_x64__abc123").expect("parses");
        assert_eq!(parsed.family, "Vendor.App_abc123");
        assert_eq!(parsed.version, "1.2.3.0");
        assert_eq!(parsed.arch, "x64");
        assert!(parse_package_full_name("not a package").is_none());
        assert!(parse_package_full_name("Vendor.App_bad_x64__abc123").is_none());
    }

    #[test]
    fn parses_product_packages_and_release_notes() {
        let product = parse_product(PRODUCT)
            .expect("json parses")
            .expect("product exists");
        assert_eq!(product.family.as_deref(), Some("Vendor.App_abc123"));
        assert_eq!(product.packages.len(), 2);
        assert_eq!(product.packages[0].version, "1.54.399.0");
        assert_eq!(product.packages[1].version, "2.54.400.0");
        assert_eq!(
            product.packages[0].release_notes.as_deref(),
            Some("Fixed audio routing.")
        );
        assert_eq!(
            product.packages[0].release_date.as_deref(),
            Some("2026-12-20")
        );
    }

    #[test]
    fn prefers_the_installed_major_branch() {
        let product = parse_product(PRODUCT)
            .expect("json parses")
            .expect("product exists");
        let installed = app(
            "windows-appx:vendor.app_abc123",
            "1.51.331.0",
            InstallSource::AppxPackage,
        );
        let selected = select_package(&product, &installed).expect("package selected");
        assert_eq!(selected.version, "1.54.399.0");
    }

    #[test]
    fn filters_appx_packages_by_family() {
        let mut product = parse_product(PRODUCT)
            .expect("json parses")
            .expect("product exists");
        product.packages.push(StorePackage {
            family: "Other.App_xyz789".to_owned(),
            version: "9.0.0.0".to_owned(),
            arch: "neutral".to_owned(),
            release_notes: None,
            release_date: None,
        });
        let installed = app(
            "windows-appx:vendor.app_abc123",
            "1.51.331.0",
            InstallSource::AppxPackage,
        );
        let selected = select_package(&product, &installed).expect("package selected");
        assert_eq!(selected.family, "Vendor.App_abc123");
    }

    #[test]
    fn returns_none_for_missing_product() {
        assert!(
            parse_product(r#"{"Product":null}"#)
                .expect("json parses")
                .is_none()
        );
    }
}
