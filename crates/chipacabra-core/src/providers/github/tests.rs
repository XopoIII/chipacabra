use super::assets::arch_preference;
use super::client::{Asset, Release};
use super::{installed_version_for_release, release_date, select_asset, verify_sha256};
use crate::version::AppVersion;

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
    #[cfg(not(target_os = "macos"))]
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
    #[cfg(not(target_os = "macos"))]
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
