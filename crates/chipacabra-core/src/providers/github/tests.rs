use super::{Asset, Release, release_date, select_asset, verify_sha256};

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
