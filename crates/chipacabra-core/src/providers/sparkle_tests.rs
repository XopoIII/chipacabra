use super::{
    MAX_DOWNLOAD_BYTES, Sparkle, is_newer, latest_applicable, parse_appcast, verify_signature,
};
use crate::version::AppVersion;
use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};

const SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
<item>
  <title>Version 2.0</title>
  <sparkle:version>20</sparkle:version>
  <sparkle:shortVersionString>2.0</sparkle:shortVersionString>
  <enclosure url="https://example.invalid/app-2.0.zip" length="10"
             sparkle:edSignature="sig" type="application/octet-stream"/>
</item>
<item>
  <title>Beta 3.0</title>
  <sparkle:version>30</sparkle:version>
  <sparkle:shortVersionString>3.0b1</sparkle:shortVersionString>
  <sparkle:channel>beta</sparkle:channel>
  <enclosure url="https://example.invalid/app-3.0.zip" length="10"
             sparkle:edSignature="sig"/>
</item>
<item>
  <title>Version 2.1</title>
  <sparkle:version>21</sparkle:version>
  <sparkle:shortVersionString>2.1</sparkle:shortVersionString>
  <sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>
  <enclosure url="https://example.invalid/app-2.1.dmg" length="10"
             sparkle:edSignature="sig"/>
</item>
  </channel>
</rss>"#;

#[test]
fn picks_latest_compatible_default_channel_item() {
    let items = parse_appcast(SAMPLE).expect("appcast parses");
    assert_eq!(items.len(), 3);
    let macos = AppVersion::parse("26.6.2");
    let chosen = latest_applicable(&items, Some(&macos)).expect("an item applies");
    assert_eq!(chosen.display_version(), "2.1");
    let old = AppVersion::parse("13.5");
    let chosen = latest_applicable(&items, Some(&old)).expect("an item applies");
    assert_eq!(chosen.display_version(), "2.0");
}

#[test]
fn selects_latest_ghostty_build_not_malformed_short_version() {
    let xml = r#"<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
      <channel>
        <item>
          <sparkle:version>8346</sparkle:version>
          <sparkle:shortVersionString>663205b5 (2024-12-20)</sparkle:shortVersionString>
          <enclosure url="https://release.files.ghostty.org/0.1.4/ghostty-macos-universal.zip"
            sparkle:edSignature="sig"/>
        </item>
        <item>
          <sparkle:version>18457</sparkle:version>
          <sparkle:shortVersionString>1.4.0</sparkle:shortVersionString>
          <enclosure url="https://release.files.ghostty.org/1.4.0/Ghostty.dmg"
            sparkle:edSignature="sig"/>
        </item>
      </channel>
    </rss>"#;
    let items = parse_appcast(xml).expect("appcast parses");
    let macos = AppVersion::parse("26.6.2");
    let chosen = latest_applicable(&items, Some(&macos)).expect("an item applies");
    assert_eq!(chosen.display_version(), "1.4.0");
    assert_eq!(chosen.version, "18457");
    let installed = AppVersion::parse("1.4.0");
    assert!(!is_newer(Some(&installed), Some("18457"), chosen));
    assert!(is_newer(Some(&installed), Some("18000"), chosen));
    assert!(is_newer(
        Some(&AppVersion::parse("1.3.1")),
        Some("15212"),
        chosen
    ));
}

#[test]
fn parses_enclosure_attribute_versions() {
    let xml = r#"<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
      <channel><item>
        <enclosure url="https://example.invalid/app.zip" length="12"
          sparkle:version="5748" sparkle:shortVersionString="1.6.8"
          sparkle:edSignature="sig"/>
      </item></channel></rss>"#;
    let items = parse_appcast(xml).expect("appcast parses");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].display_version(), "1.6.8");
    assert_eq!(items[0].version, "5748");
}

#[test]
fn verifies_eddsa_signature() {
    let signing = SigningKey::from_bytes(&[7_u8; 32]);
    let public =
        base64::engine::general_purpose::STANDARD.encode(signing.verifying_key().to_bytes());
    let data = b"archive bytes";
    let signature = base64::engine::general_purpose::STANDARD.encode(signing.sign(data).to_bytes());
    assert!(verify_signature(&public, &signature, data).is_ok());
    assert!(verify_signature(&public, &signature, b"tampered").is_err());
}

#[test]
fn parses_release_notes_and_link() {
    let xml = r#"<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
      <channel><item>
        <link>https://example.invalid/releases/2.0</link>
        <description>Fixed a crash on launch.</description>
        <sparkle:version>20</sparkle:version>
        <sparkle:shortVersionString>2.0</sparkle:shortVersionString>
        <enclosure url="https://example.invalid/app.zip" length="12"
          sparkle:edSignature="sig"/>
      </item></channel></rss>"#;
    let items = parse_appcast(xml).expect("appcast parses");
    assert_eq!(items[0].notes.as_deref(), Some("Fixed a crash on launch."));
    assert_eq!(
        items[0].link.as_deref(),
        Some("https://example.invalid/releases/2.0")
    );
}

#[test]
fn parses_ghostty_full_release_notes_link() {
    let xml = r#"<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
      <channel><item>
        <sparkle:version>18457</sparkle:version>
        <sparkle:shortVersionString>1.4.0</sparkle:shortVersionString>
        <sparkle:minimumSystemVersion>13.0.0</sparkle:minimumSystemVersion>
        <sparkle:fullReleaseNotesLink>https://ghostty.org/docs/install/release-notes/1-4-0</sparkle:fullReleaseNotesLink>
        <enclosure url="https://release.files.ghostty.org/1.4.0/Ghostty.dmg"
          type="application/octet-stream" length="34084491"
          sparkle:edSignature="x613fIeyASKH+gIkQCCHyFGVsAm7PNvM5O6mxjCHcESxGaOJ7kljsBbBbEZQHGSmINVpxNgpFt+D47CWWrdmCA=="/>
      </item></channel></rss>"#;
    let items = parse_appcast(xml).expect("appcast parses");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].display_version(), "1.4.0");
    assert_eq!(items[0].minimum_os.as_deref(), Some("13.0.0"));
    assert!(items[0].signature.is_some());
    assert_eq!(items[0].length, Some(34_084_491));
    assert_eq!(
        items[0].link.as_deref(),
        Some("https://ghostty.org/docs/install/release-notes/1-4-0")
    );
}

#[test]
fn downloads_archives_larger_than_ureq_default_limit() {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("listener binds");
    let address = listener.local_addr().expect("local address");
    let size = 12 * 1024 * 1024usize;
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("client connects");
        let mut request = [0_u8; 4096];
        let _ = stream.read(&mut request);
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
        )
        .expect("headers write");
        let chunk = vec![7_u8; 64 * 1024];
        let mut remaining = size;
        while remaining > 0 {
            let take = remaining.min(chunk.len());
            stream.write_all(&chunk[..take]).expect("body writes");
            remaining -= take;
        }
    });
    let url = format!("http://{address}/app.zip");
    let mut ignore = |_event: crate::progress::ProgressEvent| {};
    let bytes =
        Sparkle::download(&url, Some(size as u64), &mut ignore).expect("large download succeeds");
    assert_eq!(bytes.len(), size);
    server.join().expect("server finishes");

    let error = Sparkle::download(
        "http://127.0.0.1:9/app.zip",
        Some(MAX_DOWNLOAD_BYTES + 1),
        &mut ignore,
    )
    .expect_err("oversized archive is rejected");
    assert!(error.to_string().contains("larger than"));
}

#[test]
fn parses_critical_phased_and_minimum_auto_hints() {
    let xml = r#"<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
      <channel>
        <item>
          <sparkle:version>2.1</sparkle:version>
          <sparkle:shortVersionString>2.1</sparkle:shortVersionString>
          <pubDate>Mon, 05 Oct 2026 23:30:00 -0200</pubDate>
          <sparkle:minimumAutoupdateVersion>1.5</sparkle:minimumAutoupdateVersion>
          <sparkle:phasedRolloutInterval>86400</sparkle:phasedRolloutInterval>
          <sparkle:criticalUpdate sparkle:version="2.0"></sparkle:criticalUpdate>
          <enclosure url="https://example.invalid/app-2.1.zip" length="10" sparkle:edSignature="sig"/>
        </item>
        <item>
          <sparkle:version>2.2</sparkle:version>
          <sparkle:shortVersionString>2.2</sparkle:shortVersionString>
          <sparkle:tags><sparkle:criticalUpdate/></sparkle:tags>
          <enclosure url="https://example.invalid/app-2.2.zip" length="10" sparkle:edSignature="sig"/>
        </item>
      </channel>
    </rss>"#;
    let items = parse_appcast(xml).expect("appcast parses");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].pub_date.as_deref(), Some("2026-10-06"));
    assert!(items[0].critical_update);
    assert_eq!(items[0].critical_below.as_deref(), Some("2.0"));
    assert_eq!(items[0].minimum_autoupdate_version.as_deref(), Some("1.5"));
    assert_eq!(items[0].phased_rollout_interval_secs, Some(86_400));
    assert!(items[1].critical_update);
    assert_eq!(items[1].critical_below, None);
    assert_eq!(items[1].pub_date, None);
    assert_eq!(items[1].phased_rollout_interval_secs, None);
}
