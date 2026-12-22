use super::{AuthAction, Cli, Command, ScheduleAction};
use clap::Parser;

#[test]
fn parses_planned_cli_commands() {
    let cli = Cli::try_parse_from([
        "cpc",
        "learn",
        "AmneziaVPN",
        "https://github.com/amnezia-vpn/amnezia-client/",
        "--asset",
        "macos-arm64.dmg",
    ])
    .expect("learn parses");
    match cli.command {
        Some(Command::Learn {
            name, repo, asset, ..
        }) => {
            assert_eq!(name, "AmneziaVPN");
            assert_eq!(
                repo.as_deref(),
                Some("https://github.com/amnezia-vpn/amnezia-client/")
            );
            assert_eq!(asset.as_deref(), Some("macos-arm64.dmg"));
        }
        other => panic!("unexpected command {other:?}"),
    }

    let cli =
        Cli::try_parse_from(["cpc", "auth", "login", "--token-stdin"]).expect("auth login parses");
    assert!(matches!(
        cli.command,
        Some(Command::Auth {
            action: AuthAction::Login { token_stdin: true }
        })
    ));

    let cli = Cli::try_parse_from(["cpc", "orphans", "--json"]).expect("orphans parses");
    assert!(matches!(cli.command, Some(Command::Orphans { json: true })));

    let cli = Cli::try_parse_from(["cpc", "sync", "--id", "abc123"]).expect("sync parses");
    match cli.command {
        Some(Command::Sync { id, .. }) => assert_eq!(id.as_deref(), Some("abc123")),
        other => panic!("unexpected command {other:?}"),
    }

    let cli = Cli::try_parse_from([
        "cpc", "schedule", "enable", "--at", "03:05", "--mode", "auto",
    ])
    .expect("schedule parses");
    assert!(matches!(
        cli.command,
        Some(Command::Schedule {
            action: ScheduleAction::Enable { .. }
        })
    ));
}

#[test]
fn parses_clean_command() {
    let cli = Cli::try_parse_from([
        "cpc",
        "cleanup",
        "--id",
        "a",
        "--id",
        "b",
        "--all",
        "--include-review",
        "--yes",
        "--json",
    ])
    .expect("clean parses");
    match cli.command {
        Some(Command::Clean {
            ids,
            all,
            include_review,
            dry_run,
            yes,
            json,
        }) => {
            assert_eq!(ids, vec!["a", "b"]);
            assert!(all);
            assert!(include_review);
            assert!(!dry_run);
            assert!(yes);
            assert!(json);
        }
        other => panic!("unexpected command {other:?}"),
    }
}

#[test]
fn parses_maintenance_command() {
    let cli = Cli::try_parse_from([
        "cpc",
        "maintenance",
        "--provider",
        "brew",
        "--id",
        "brew.cleanup",
        "--dry-run",
    ])
    .expect("maintenance parses");
    match cli.command {
        Some(Command::Maintenance {
            providers,
            ids,
            dry_run,
            yes,
            json,
        }) => {
            assert_eq!(providers, vec!["brew"]);
            assert_eq!(ids, vec!["brew.cleanup"]);
            assert!(dry_run);
            assert!(!yes);
            assert!(!json);
        }
        other => panic!("unexpected command {other:?}"),
    }
}

#[test]
fn parses_uninstall_doctor_and_quarantine() {
    let cli = Cli::try_parse_from([
        "cpc",
        "uninstall",
        "Krita",
        "--leftover",
        "one",
        "--dry-run",
        "--json",
    ])
    .expect("uninstall parses");
    match cli.command {
        Some(Command::Uninstall {
            target,
            leftovers,
            dry_run,
            yes,
            json,
        }) => {
            assert_eq!(target, "Krita");
            assert_eq!(leftovers, vec!["one"]);
            assert!(dry_run);
            assert!(!yes);
            assert!(json);
        }
        other => panic!("unexpected command {other:?}"),
    }

    let cli = Cli::try_parse_from(["cpc", "doctor", "--fix", "--json"]).expect("doctor fix parses");
    assert!(matches!(
        cli.command,
        Some(Command::Doctor {
            fix: true,
            json: true
        })
    ));
    let cli = Cli::try_parse_from(["cpc", "quarantine", "--json"]).expect("quarantine parses");
    assert!(matches!(
        cli.command,
        Some(Command::Quarantine { json: true })
    ));
}

#[test]
fn parses_storage_command() {
    let cli = Cli::try_parse_from([
        "cpc", "storage", "--path", "/tmp", "--limit", "5", "--files", "100", "--json",
    ])
    .expect("storage parses");
    match cli.command {
        Some(Command::Storage {
            path,
            limit,
            files,
            json,
        }) => {
            assert_eq!(path.as_deref(), Some(std::path::Path::new("/tmp")));
            assert_eq!(limit, 5);
            assert_eq!(files, Some(100));
            assert!(json);
        }
        other => panic!("unexpected command {other:?}"),
    }
}
