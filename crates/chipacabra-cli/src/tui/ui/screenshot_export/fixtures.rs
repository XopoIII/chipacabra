//! Demo fixtures for the headless TUI screenshot exporter.

use std::path::PathBuf;

use chipacabra_app::CheckResults;
use chipacabra_core::leftovers::{Leftover, LeftoverKind, LeftoverRisk};
use chipacabra_core::model::{
    AppMeta, AppUpdate, EntryId, InstallInfo, InstallSource, InstalledApp, ReportedVersions, Scope,
};
use chipacabra_core::ops::UpToDateApp;
use chipacabra_core::version::AppVersion;

#[expect(clippy::too_many_arguments, reason = "compact demo fixture helper")]
fn demo_update(
    name: &str,
    publisher: &str,
    version: &str,
    available: &str,
    provider: &str,
    package: &str,
    released: &str,
    install_path: &str,
    release_notes: &str,
    release_url: &str,
    scope: Scope,
    source_tag: Option<&str>,
) -> AppUpdate {
    let source = if scope.wsl_distro().is_some() {
        InstallSource::WslPackage
    } else if provider == "winget" {
        InstallSource::WindowsRegistry
    } else if provider == "sparkle" || provider == "github" {
        InstallSource::MacApplication
    } else {
        InstallSource::PackageManager
    };
    AppUpdate {
        app: InstalledApp {
            entry_id: EntryId::new(format!("{provider}:{package}")),
            name: name.to_owned(),
            publisher: Some(publisher.to_owned()),
            version: Some(AppVersion::parse(version)),
            reported_versions: ReportedVersions::default(),
            source,
            install: InstallInfo {
                location: Some(PathBuf::from(install_path)),
                executable: None,
                exe: None,
            },
            uninstall: None,
            meta: AppMeta::default(),
        },
        package: package.to_owned(),
        available: available.to_owned(),
        provider: provider.to_owned(),
        source: source_tag.map(str::to_owned),
        current_released: None,
        available_released: Some(released.to_owned()),
        release_notes: Some(release_notes.to_owned()),
        release_url: Some(release_url.to_owned()),
        scope,
    }
}

fn demo_up_to_date(
    name: &str,
    publisher: &str,
    version: &str,
    provider: &str,
    source_id: &str,
    install_path: &str,
) -> UpToDateApp {
    UpToDateApp {
        app: InstalledApp {
            entry_id: EntryId::new(format!("{provider}:{source_id}")),
            name: name.to_owned(),
            publisher: Some(publisher.to_owned()),
            version: Some(AppVersion::parse(version)),
            reported_versions: ReportedVersions::default(),
            source: InstallSource::MacApplication,
            install: InstallInfo {
                location: Some(PathBuf::from(install_path)),
                executable: None,
                exe: None,
            },
            uninstall: None,
            meta: AppMeta::default(),
        },
        provider: provider.to_owned(),
        source: Some(source_id.to_owned()),
    }
}

#[expect(clippy::too_many_lines, reason = "curated multi-provider demo fixture")]
pub(super) fn demo_results() -> CheckResults {
    let mut results = CheckResults {
        checked_at: 1_766_480_000,
        ..CheckResults::default()
    };
    results.updates = vec![
        demo_update(
            "Visual Studio Code",
            "Microsoft Corporation",
            "1.95.3",
            "1.96.2",
            "winget",
            "Microsoft.VisualStudioCode",
            "2026-12-20",
            "C:\\Program Files\\Microsoft VS Code",
            "- Faster TypeScript & Rust workspace indexing.\n- Improved terminal GPU glyph atlas and inline diff controls.\n- Security fixes for Electron and Chromium.",
            "https://code.visualstudio.com/updates/v1_96",
            Scope::Host,
            None,
        ),
        demo_update(
            "Ghostty",
            "Mitchell Hashimoto",
            "1.0.1",
            "2.0.0",
            "sparkle",
            "com.mitchellh.ghostty",
            "2026-12-22",
            "/Applications/Ghostty.app",
            "- Native split zoom & quick terminal animation.\n- Signed EdDSA Sparkle delta updates.\n- Lower idle memory usage and sharper box-drawing.",
            "https://ghostty.org/docs/install/release-notes/2-0-0",
            Scope::Host,
            None,
        ),
        demo_update(
            "ripgrep",
            "Andrew Gallant",
            "14.1.0",
            "14.1.1",
            "github",
            "BurntSushi/ripgrep",
            "2026-12-19",
            "/usr/local/bin/rg",
            "- Fixes PCRE2 multiline edge case on UTF-8 boundaries.\n- Verified SHA-256 release archive.",
            "https://github.com/BurntSushi/ripgrep/releases/tag/14.1.1",
            Scope::Host,
            None,
        ),
        demo_update(
            "Firefox",
            "Mozilla",
            "133.0.3",
            "134.0",
            "brew",
            "firefox",
            "2026-12-21",
            "/Applications/Firefox.app",
            "- Hardware-accelerated HEVC playback and WebGPU polish.\n- Reduced background tab power draw.",
            "https://www.mozilla.org/firefox/134.0/releasenotes/",
            Scope::Host,
            None,
        ),
        demo_update(
            "TypeScript",
            "Microsoft",
            "5.6.3",
            "5.7.2",
            "npm",
            "typescript",
            "2026-12-18",
            "~/.nvm/versions/node/v22.14.0/lib/node_modules/typescript",
            "- Checks for never-initialized variables.\n- Faster project startup on large monorepos.",
            "https://github.com/microsoft/TypeScript/releases/tag/v5.7.2",
            Scope::Host,
            None,
        ),
        demo_update(
            "cargo-nextest",
            "nextest-rs",
            "0.9.85",
            "0.9.87",
            "cargo",
            "cargo-nextest",
            "2026-12-17",
            "~/.cargo/bin/cargo-nextest",
            "- Improved flaky test summaries and archive extraction speed.",
            "https://github.com/nextest-rs/nextest/releases",
            Scope::Host,
            None,
        ),
        demo_update(
            "macOS Sequoia 15.4",
            "Apple",
            "15.3.2",
            "15.4",
            "macos-update",
            "macOS Sequoia 15.4-24E248",
            "2026-12-22",
            "/System/Library/CoreServices",
            "Security fixes and stability improvements for macOS Sequoia.",
            "https://support.apple.com/en-us/100100",
            Scope::Host,
            None,
        ),
        demo_update(
            "Safari",
            "Apple",
            "18.3",
            "18.4",
            "macos-update",
            "Safari18.4SequoiaAuto-18.4",
            "2026-12-22",
            "/Applications/Safari.app",
            "WebKit security updates and performance improvements.",
            "https://support.apple.com/en-us/100100",
            Scope::Host,
            None,
        ),
        demo_update(
            "curl",
            "Ubuntu",
            "8.5.0-2ubuntu10.4",
            "8.5.0-2ubuntu10.6",
            "wsl",
            "curl",
            "2026-12-21",
            "/usr/bin/curl",
            "Security update for libcurl HTTP/2 stream handling inside Ubuntu WSL2.",
            "https://ubuntu.com/security/notices",
            Scope::Wsl {
                distro: "Ubuntu".to_owned(),
            },
            Some("apt"),
        ),
        demo_update(
            "openssl",
            "Ubuntu",
            "3.0.13-0ubuntu3.4",
            "3.0.13-0ubuntu3.5",
            "wsl",
            "openssl",
            "2026-12-20",
            "/usr/bin/openssl",
            "TLS certificate validation hardening inside Ubuntu WSL2.",
            "https://ubuntu.com/security/notices",
            Scope::Wsl {
                distro: "Ubuntu".to_owned(),
            },
            Some("apt"),
        ),
        demo_update(
            "neovim",
            "Arch Linux",
            "0.10.2-1",
            "0.10.3-1",
            "wsl",
            "neovim",
            "2026-12-22",
            "/usr/bin/nvim",
            "Tree-sitter parser updates and LSP inlay-hint stability fixes.",
            "https://github.com/neovim/neovim/releases/tag/v0.10.3",
            Scope::Wsl {
                distro: "Arch".to_owned(),
            },
            Some("pacman"),
        ),
    ];
    results.skipped = vec![demo_update(
        "Docker Desktop",
        "Docker Inc.",
        "4.36.0",
        "4.37.0",
        "winget",
        "Docker.DockerDesktop",
        "2026-12-16",
        "C:\\Program Files\\Docker\\Docker",
        "Skipped until compose v2.32 compatibility is confirmed.",
        "https://docs.docker.com/desktop/release-notes/",
        Scope::Host,
        None,
    )];
    results.up_to_date = vec![
        demo_up_to_date(
            "Zed",
            "Zed Industries",
            "0.168.2",
            "sparkle",
            "dev.zed.Zed",
            "/Applications/Zed.app",
        ),
        demo_up_to_date(
            "Obsidian",
            "Obsidian",
            "1.7.7",
            "brew",
            "obsidian",
            "/Applications/Obsidian.app",
        ),
        demo_up_to_date(
            "1Password",
            "AgileBits",
            "8.10.56",
            "brew",
            "1password",
            "/Applications/1Password.app",
        ),
        demo_up_to_date(
            "7-Zip",
            "Igor Pavlov",
            "24.09",
            "winget",
            "7zip.7zip",
            "C:\\Program Files\\7-Zip",
        ),
        demo_up_to_date(
            "bat",
            "sharkdp",
            "0.24.0",
            "cargo",
            "bat",
            "~/.cargo/bin/bat",
        ),
        demo_up_to_date(
            "ruff",
            "Astral",
            "0.8.4",
            "pipx",
            "ruff",
            "~/.local/bin/ruff",
        ),
    ];
    results.wsl_packages = vec![
        demo_update(
            "git",
            "Ubuntu",
            "2.43.0-1",
            "2.43.0-1",
            "wsl",
            "git",
            "2026-11-12",
            "/usr/bin/git",
            "",
            "",
            Scope::Wsl {
                distro: "Ubuntu".to_owned(),
            },
            Some("apt"),
        ),
        demo_update(
            "ripgrep",
            "Arch Linux",
            "14.1.1-1",
            "14.1.1-1",
            "wsl",
            "ripgrep",
            "2026-12-19",
            "/usr/bin/rg",
            "",
            "",
            Scope::Wsl {
                distro: "Arch".to_owned(),
            },
            Some("pacman"),
        ),
    ];
    results.system_packages = Vec::new();
    results.unmanaged = vec![
        InstalledApp {
            entry_id: EntryId::new("unmanaged:keka"),
            name: "Keka".to_owned(),
            publisher: Some("aONe".to_owned()),
            version: Some(AppVersion::parse("1.4.4")),
            reported_versions: ReportedVersions::default(),
            source: InstallSource::MacApplication,
            install: InstallInfo {
                location: Some(PathBuf::from("/Applications/Keka.app")),
                executable: None,
                exe: None,
            },
            uninstall: None,
            meta: AppMeta::default(),
        },
        InstalledApp {
            entry_id: EntryId::new("unmanaged:blender-portable"),
            name: "Blender Portable".to_owned(),
            publisher: Some("Blender Foundation".to_owned()),
            version: Some(AppVersion::parse("4.3.1")),
            reported_versions: ReportedVersions::default(),
            source: InstallSource::LocalAppData,
            install: InstallInfo {
                location: Some(PathBuf::from("C:\\Tools\\Blender")),
                executable: None,
                exe: None,
            },
            uninstall: None,
            meta: AppMeta::default(),
        },
    ];
    results.leftovers = demo_leftovers();
    results
}

fn demo_leftovers() -> Vec<Leftover> {
    vec![
        Leftover {
            id: "leftover:orphaned-app-1".to_owned(),
            kind: LeftoverKind::OrphanedApp,
            name: "Old Postman Agent".to_owned(),
            detail: "Uninstall entry left behind; recorded install folder is gone".to_owned(),
            path: Some(PathBuf::from(
                "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PostmanAgent",
            )),
            reason: "Recorded install path no longer exists".to_owned(),
            size_bytes: 184 * 1024 * 1024,
            risk: LeftoverRisk::Safe,
            detail_message: None,
            reason_message: None,
        },
        Leftover {
            id: "leftover:shortcut-1".to_owned(),
            kind: LeftoverKind::BrokenShortcut,
            name: "Zoom Workplace.lnk".to_owned(),
            detail: "Start Menu shortcut points to missing Zoom.exe".to_owned(),
            path: Some(PathBuf::from(
                "C:\\Users\\alex\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Zoom.lnk",
            )),
            reason: "Target executable is missing".to_owned(),
            size_bytes: 4096,
            risk: LeftoverRisk::Safe,
            detail_message: None,
            reason_message: None,
        },
        Leftover {
            id: "leftover:autostart-1".to_owned(),
            kind: LeftoverKind::OrphanedAutostart,
            name: "com.adobe.GC.Invoker-1.0.plist".to_owned(),
            detail: "LaunchAgent invokes missing AdobeGCClient binary".to_owned(),
            path: Some(PathBuf::from(
                "~/Library/LaunchAgents/com.adobe.GC.Invoker-1.0.plist",
            )),
            reason: "Autostart target binary does not exist".to_owned(),
            size_bytes: 12 * 1024,
            risk: LeftoverRisk::Safe,
            detail_message: None,
            reason_message: None,
        },
        Leftover {
            id: "leftover:wsl-config-1".to_owned(),
            kind: LeftoverKind::WslResidualConfig,
            name: "postgresql-15".to_owned(),
            detail: "WSL Ubuntu (apt) · residual config left after package removal".to_owned(),
            path: Some(PathBuf::from("/etc/postgresql/15")),
            reason: "Removed apt package still has residual config".to_owned(),
            size_bytes: 14 * 1024 * 1024,
            risk: LeftoverRisk::Safe,
            detail_message: None,
            reason_message: None,
        },
        Leftover {
            id: "leftover:orphan-data-1".to_owned(),
            kind: LeftoverKind::OrphanedData,
            name: "com.figma.Desktop".to_owned(),
            detail: "No installed app owns ~/Library/Caches/com.figma.Desktop".to_owned(),
            path: Some(PathBuf::from("~/Library/Caches/com.figma.Desktop")),
            reason: "Bundle id is not used by any installed application".to_owned(),
            size_bytes: 412 * 1024 * 1024,
            risk: LeftoverRisk::Review,
            detail_message: None,
            reason_message: None,
        },
    ]
}

mod maintenance;
mod secondary;

pub(crate) use maintenance::demo_maintenance;
pub(crate) use secondary::{demo_doctor, demo_history, demo_quarantine};
