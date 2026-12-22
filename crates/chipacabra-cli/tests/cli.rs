//! Basic integration checks for the `cpc` binary.

use std::process::Command;

#[expect(clippy::expect_used, reason = "integration test helper")]
fn cpc(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cpc"))
        .args(args)
        .output()
        .expect("cpc runs")
}

#[test]
fn version_and_help_succeed() {
    let version = cpc(&["--version"]);
    assert!(version.status.success());
    let text = String::from_utf8_lossy(&version.stdout);
    assert!(text.contains("cpc"));

    let help = cpc(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    for command in ["clean", "maintenance", "uninstall", "quarantine", "tui"] {
        assert!(text.contains(command), "help mentions {command}");
    }
}

#[test]
fn help_describes_new_cleanup_commands() {
    for command in ["clean", "maintenance", "uninstall"] {
        let help = cpc(&[command, "--help"]);
        assert!(help.status.success(), "{command} --help succeeds");
        let text = String::from_utf8_lossy(&help.stdout);
        assert!(text.contains("--dry-run"), "{command} documents --dry-run");
        assert!(text.contains("--yes"), "{command} documents --yes");
        assert!(text.contains("--json"), "{command} documents --json");
    }
}
