//! Secondary demo fixtures (doctor, quarantine, history) for the TUI screenshot exporter.

use std::path::PathBuf;

use chipacabra_core::doctor::Check;
use chipacabra_core::quarantine::{Item as QuarantineItem, Manifest};
use chipacabra_core::state::HistoryEntry;

pub(crate) fn demo_doctor() -> Vec<Check> {
    vec![
        Check {
            id: "cache".to_owned(),
            label: "Cache directory".to_owned(),
            status: "ok".to_owned(),
            detail: "~/.cache/chipacabra".to_owned(),
        },
        Check {
            id: "github-token".to_owned(),
            label: "GitHub account".to_owned(),
            status: "ok".to_owned(),
            detail: "signed in as @xopoiii (Keychain); 4972/5000 API requests left".to_owned(),
        },
        Check {
            id: "brew".to_owned(),
            label: "Homebrew".to_owned(),
            status: "ok".to_owned(),
            detail: "Homebrew 4.4.12".to_owned(),
        },
        Check {
            id: "wsl".to_owned(),
            label: "WSL".to_owned(),
            status: "ok".to_owned(),
            detail: "Ubuntu, Arch".to_owned(),
        },
    ]
}

pub(crate) fn demo_quarantine() -> Vec<Manifest> {
    vec![Manifest {
        id: "20261223-101500-slack-cache".to_owned(),
        created_at: 1_766_476_500,
        label: "Old Slack helper & cache".to_owned(),
        items: vec![QuarantineItem::File {
            original: PathBuf::from("~/Library/Caches/com.tinyspeck.slackmacgap"),
            stored: "000-cache".to_owned(),
        }],
    }]
}

pub(crate) fn demo_history() -> Vec<HistoryEntry> {
    vec![
        HistoryEntry {
            timestamp: 1_766_472_000,
            action: "install".to_owned(),
            name: "Zed".to_owned(),
            package: Some("dev.zed.Zed".to_owned()),
            ok: true,
            detail: "updated 0.167.0 -> 0.168.2 in 14s".to_owned(),
            detail_message: None,
        },
        HistoryEntry {
            timestamp: 1_766_474_200,
            action: "install".to_owned(),
            name: "1Password".to_owned(),
            package: Some("1password".to_owned()),
            ok: true,
            detail: "updated 8.10.54 -> 8.10.56 in 9s".to_owned(),
            detail_message: None,
        },
        HistoryEntry {
            timestamp: 1_766_476_500,
            action: "cleanup".to_owned(),
            name: "Old Slack helper & cache".to_owned(),
            package: None,
            ok: true,
            detail: "removed 3 item(s)".to_owned(),
            detail_message: None,
        },
    ]
}
