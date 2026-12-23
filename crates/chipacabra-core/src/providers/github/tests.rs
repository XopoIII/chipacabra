use super::assets::{arch_preference, select_wsl_asset, verify_sha256};
use super::client::{Asset, Release, RepoInfo};
use super::client::{format_reset, parse_latest_release, status_error};
use super::{build_preview, installed_version_for_release, release_date, select_asset};
use crate::providers::ProviderError;
use crate::version::AppVersion;

#[test]
fn maps_auth_and_rate_limit_statuses() {
    let headers = ureq::http::HeaderMap::new();
    assert!(matches!(
        status_error(401, &headers, "github test"),
        ProviderError::Unauthorized(_)
    ));
    assert!(matches!(
        status_error(429, &headers, "github test"),
        ProviderError::RateLimited(_)
    ));
    assert!(matches!(
        status_error(404, &headers, "github test"),
        ProviderError::NotFound(_)
    ));
    assert_eq!(format_reset(0), "00:00 UTC");
    assert_eq!(format_reset(3_600), "01:00 UTC");
}

#[test]
fn maps_a_missing_latest_release_to_no_release() {
    let error = parse_latest_release("KDE/krita", None).expect_err("no release");
    assert!(matches!(error, ProviderError::NoRelease(_)));
    assert_eq!(
        error.to_string(),
        "github KDE/krita has no published releases"
    );
}

fn release() -> Release {
    Release {
        tag_name: "v2.0.0".to_owned(),
        published_at: Some("2026-12-16T10:00:00Z".to_owned()),
        body: None,
        html_url: None,
        assets: vec![
            Asset {
                name: "app-2.0.0.zip".to_owned(),
                browser_download_url: "https://example.invalid/app.zip".to_owned(),
                digest: None,
            },
            Asset {
                name: "app-2.0.0-setup.exe".to_owned(),
                browser_download_url: "https://example.invalid/app-setup.exe".to_owned(),
                digest: Some(
                    "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
                        .to_owned(),
                ),
            },
            Asset {
                name: "app-2.0.0.msi".to_owned(),
                browser_download_url: "https://example.invalid/app.msi".to_owned(),
                digest: None,
            },
            Asset {
                name: "app-2.0.0.dmg".to_owned(),
                browser_download_url: "https://example.invalid/app.dmg".to_owned(),
                digest: None,
            },
            Asset {
                name: "app-2.0.0.pkg".to_owned(),
                browser_download_url: "https://example.invalid/app.pkg".to_owned(),
                digest: None,
            },
        ],
    }
}

#[test]
fn selects_assets_by_pattern_and_preference() {
    let release = release();
    #[cfg(target_os = "macos")]
    {
        assert_eq!(
            select_asset(&release, Some(".pkg")).map(|asset| asset.name.as_str()),
            Some("app-2.0.0.pkg")
        );
        assert_eq!(
            select_asset(&release, None).map(|asset| asset.name.as_str()),
            Some("app-2.0.0.dmg")
        );
        assert_eq!(
            select_asset(&release, Some("-portable")).map(|asset| asset.name.as_str()),
            None
        );
    }
    #[cfg(target_os = "linux")]
    {
        assert_eq!(
            select_asset(&release, Some(".zip")).map(|asset| asset.name.as_str()),
            Some("app-2.0.0.zip")
        );
        assert_eq!(
            select_asset(&release, None).map(|asset| asset.name.as_str()),
            Some("app-2.0.0.zip")
        );
        assert_eq!(
            select_asset(&release, Some("-portable")).map(|asset| asset.name.as_str()),
            None
        );
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        assert_eq!(
            select_asset(&release, Some("-setup")).map(|asset| asset.name.as_str()),
            Some("app-2.0.0-setup.exe")
        );
        assert_eq!(
            select_asset(&release, None).map(|asset| asset.name.as_str()),
            Some("app-2.0.0.msi")
        );
        assert_eq!(
            select_asset(&release, Some("-portable")).map(|asset| asset.name.as_str()),
            None
        );
    }
}

#[test]
fn verifies_sha256_when_known() {
    let bytes = b"test";
    let digest = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    assert!(verify_sha256(bytes, None).is_ok());
    assert!(verify_sha256(bytes, Some(digest)).is_ok());
    assert!(verify_sha256(bytes, Some(&format!("sha256:{digest}"))).is_ok());
    assert!(verify_sha256(bytes, Some("00")).is_err());
}

#[test]
fn compares_bundle_short_version_with_numeric_build_suffix() {
    let installed = AppVersion::parse("5.1.1");
    let current = installed_version_for_release(
        Some(&installed),
        Some("10"),
        &AppVersion::parse("v5.1.1.10"),
    )
    .expect("installed version");
    assert_eq!(current.as_str(), "5.1.1.10");
    assert_eq!(current, AppVersion::parse("5.1.1.10"));
    assert!(current >= AppVersion::parse("5.1.1.10"));

    let older_release =
        installed_version_for_release(Some(&installed), Some("10"), &AppVersion::parse("5.1.1.9"))
            .expect("installed version");
    assert!(older_release >= AppVersion::parse("5.1.1.9"));

    let next = installed_version_for_release(
        Some(&installed),
        Some("10"),
        &AppVersion::parse("v5.1.1.11"),
    )
    .expect("installed version");
    assert!(next < AppVersion::parse("v5.1.1.11"));
}

#[test]
fn keeps_short_version_for_unrelated_or_non_numeric_releases() {
    let installed = AppVersion::parse("5.1.1");
    let major =
        installed_version_for_release(Some(&installed), Some("10"), &AppVersion::parse("5.2.0"))
            .expect("installed version");
    assert_eq!(major.as_str(), "5.1.1");
    assert!(major < AppVersion::parse("5.2.0"));

    let non_numeric = installed_version_for_release(
        Some(&installed),
        Some("10a"),
        &AppVersion::parse("5.1.1.10"),
    )
    .expect("installed version");
    assert_eq!(non_numeric.as_str(), "5.1.1");
    assert!(non_numeric < AppVersion::parse("5.1.1.10"));

    let composite = AppVersion::parse("5.1.1.10");
    let already_composite =
        installed_version_for_release(Some(&composite), Some("10"), &AppVersion::parse("5.1.1.11"))
            .expect("installed version");
    assert_eq!(already_composite.as_str(), "5.1.1.10");
    assert!(already_composite < AppVersion::parse("5.1.1.11"));

    assert!(installed_version_for_release(None, Some("10"), &AppVersion::parse("1.0")).is_none());
}

#[test]
fn keeps_newer_prerelease_installed_version() {
    let installed = AppVersion::parse("10.1beta04 (build 6620)");
    let current = installed_version_for_release(
        Some(&installed),
        Some("6620"),
        &AppVersion::parse("v10.0.3"),
    )
    .expect("installed version");
    assert_eq!(current.as_str(), "10.1beta04 (build 6620)");
    assert!(current > AppVersion::parse("v10.0.3"));
}

#[test]
fn extracts_publication_dates_from_releases() {
    let release = release();
    assert_eq!(release_date(&release).as_deref(), Some("2026-12-16"));

    let mut missing = release.clone();
    missing.published_at = None;
    assert_eq!(release_date(&missing), None);

    let mut malformed = release;
    malformed.published_at = Some("16.12.2026".to_owned());
    assert_eq!(release_date(&malformed), None);
}

#[test]
fn previews_a_repository_with_a_release_and_without_one() {
    let info = RepoInfo {
        full_name: "KDE/krita".to_owned(),
        description: Some("Digital painting".to_owned()),
        stars: 100,
        html_url: Some("https://github.com/KDE/krita".to_owned()),
        language: Some("C++".to_owned()),
        pushed_at: Some("2026-12-01T00:00:00Z".to_owned()),
        archived: false,
        fork: false,
    };
    let release = release();
    let preview = build_preview(&info, Some(&release), None);
    assert_eq!(preview.full_name, "KDE/krita");
    assert_eq!(preview.latest_tag.as_deref(), Some("v2.0.0"));
    assert!(
        preview
            .compatible_assets
            .iter()
            .any(|name| name.starts_with("app-2.0.0"))
    );
    assert!(preview.selected_asset.is_some());
    assert!(preview.warning.is_none());

    let archived = RepoInfo {
        archived: true,
        ..info.clone()
    };
    let preview = build_preview(&archived, Some(&release), None);
    assert!(
        preview
            .warning
            .as_deref()
            .unwrap_or("")
            .contains("archived")
    );

    let error = ProviderError::Unavailable("rate limited".to_owned());
    let preview = build_preview(&info, None, Some(&error));
    assert!(preview.selected_asset.is_none());
    assert!(
        preview
            .warning
            .as_deref()
            .unwrap_or("")
            .contains("no latest release")
    );

    let no_release =
        ProviderError::NoRelease("github KDE/krita has no published releases".to_owned());
    let preview = build_preview(&info, None, Some(&no_release));
    assert!(preview.selected_asset.is_none());
    let warning = preview.warning.as_deref().unwrap_or("");
    assert!(warning.contains("has no published releases"));
    assert!(warning.contains("installer assets"));
    assert!(!warning.contains("provider backend is not available"));
    assert!(!warning.contains("HTTP 404"));
}

#[test]
fn prefers_asset_for_current_architecture() {
    let arm = "app_arm64";
    let x64 = "app_x64";
    let (preferred, fallback) = if crate::config::platform_arch() == "aarch64" {
        (arm, x64)
    } else {
        (x64, arm)
    };
    assert!(arch_preference(preferred) < arch_preference(fallback));
    #[cfg(target_os = "macos")]
    let names = (format!("{preferred}.dmg"), format!("{fallback}.dmg"));
    #[cfg(target_os = "linux")]
    let names = (format!("{preferred}.tar.gz"), format!("{fallback}.tar.gz"));
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let names = (format!("{preferred}.exe"), format!("{fallback}.exe"));
    let release = Release {
        tag_name: "v1.0.0".to_owned(),
        published_at: None,
        body: None,
        html_url: None,
        assets: vec![
            Asset {
                name: names.1,
                browser_download_url: "https://example.invalid/fallback".to_owned(),
                digest: None,
            },
            Asset {
                name: names.0.clone(),
                browser_download_url: "https://example.invalid/preferred".to_owned(),
                digest: None,
            },
        ],
    };
    assert_eq!(
        select_asset(&release, None).map(|asset| asset.name.as_str()),
        Some(names.0.as_str())
    );
}

#[test]
fn selects_linux_assets_for_wsl() {
    let asset = |name: &str| Asset {
        name: name.to_owned(),
        browser_download_url: format!("https://example.invalid/{name}"),
        digest: None,
    };
    let release = Release {
        tag_name: "v1.0.0".to_owned(),
        published_at: None,
        body: None,
        html_url: None,
        assets: vec![
            asset("app.exe"),
            asset("app.tar.gz"),
            asset("app.rpm"),
            asset("app.deb"),
            asset("app-portable.bin"),
        ],
    };
    assert_eq!(
        select_wsl_asset(&release, None).map(|asset| asset.name.as_str()),
        Some("app.deb")
    );
    assert_eq!(
        select_wsl_asset(&release, Some(".tar.gz")).map(|asset| asset.name.as_str()),
        Some("app.tar.gz")
    );
    assert_eq!(
        select_wsl_asset(&release, Some("-portable")).map(|asset| asset.name.as_str()),
        Some("app-portable.bin")
    );
}
