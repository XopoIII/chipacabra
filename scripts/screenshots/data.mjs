/**
 * Curated demo data for reproducible GUI screenshots.
 *
 * Uses real native `.app` bundle icons extracted via macOS `sips` (the exact
 * same mechanism `chipacabra-core::icon::macos` uses) when those apps are
 * installed locally, and falls back to `null` so `AppTile` renders the real
 * monogram tile (never fake SVG art).
 *
 * All authored prose uses the GUI's own i18n `TextMessage` keys so EN/RU/ZH
 * screenshots stay 100% localized.
 */

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import path from "node:path";

function extractMacAppIcon(appPath, tempDir) {
  if (process.platform !== "darwin" || !existsSync(appPath)) return null;
  try {
    const plistPath = path.join(appPath, "Contents", "Info.plist");
    if (!existsSync(plistPath)) return null;
    const raw = execFileSync(
      "/usr/bin/plutil",
      ["-extract", "CFBundleIconFile", "raw", "-o", "-", plistPath],
      { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] },
    ).trim();
    if (!raw) return null;
    const fileName = raw.endsWith(".icns") ? raw : `${raw}.icns`;
    const icnsPath = path.join(appPath, "Contents", "Resources", fileName);
    if (!existsSync(icnsPath)) return null;

    mkdirSync(tempDir, { recursive: true });
    const safeName = path.basename(appPath, ".app").replace(/[^a-zA-Z0-9_-]/g, "_");
    const pngPath = path.join(tempDir, `${safeName}.png`);
    execFileSync("sips", ["-s", "format", "png", "-Z", "64", icnsPath, "--out", pngPath], {
      stdio: "ignore",
    });
    const bytes = readFileSync(pngPath);
    return `data:image/png;base64,${bytes.toString("base64")}`;
  } catch {
    return null;
  }
}

export function createDemoMockData(tempDir) {
  const iconDir = path.join(tempDir, "icons");
  const nativeIcons = {
    ghostty: extractMacAppIcon("/Applications/Ghostty.app", iconDir),
    zed: extractMacAppIcon("/Applications/Zed.app", iconDir),
    chrome: extractMacAppIcon("/Applications/Google Chrome.app", iconDir),
    bitwarden: extractMacAppIcon("/Applications/Bitwarden.app", iconDir),
    telegram: extractMacAppIcon("/Applications/Telegram.app", iconDir),
    vlc: extractMacAppIcon("/Applications/VLC.app", iconDir),
    keka: extractMacAppIcon("/Applications/Keka.app", iconDir),
    appcleaner: extractMacAppIcon("/Applications/AppCleaner.app", iconDir),
    maccy: extractMacAppIcon("/Applications/Maccy.app", iconDir),
  };

  const updates = [
    {
      package: "com.mitchellh.ghostty",
      provider: "sparkle",
      name: "Ghostty",
      publisher: "Mitchell Hashimoto",
      version: "1.3.2",
      available: "2.0.0",
      currentReleased: "2026-10-14",
      availableReleased: "2026-12-22",
      releaseNotes:
        "- Native split zoom and smooth quick-terminal transitions.\n- Verified EdDSA Sparkle delta updates.\n- Lower idle memory usage and sharper box-drawing glyphs.",
      releaseUrl: "https://ghostty.org/docs/install/release-notes/2-0-0",
      icon: nativeIcons.ghostty,
      installPath: "/Applications/Ghostty.app",
      bundleId: "com.mitchellh.ghostty",
      installSource: "macOS Application",
    },
    {
      package: "dev.zed.Zed",
      provider: "sparkle",
      name: "Zed",
      publisher: "Zed Industries",
      version: "1.32.4",
      available: "1.33.0",
      currentReleased: "2026-12-10",
      availableReleased: "2026-12-21",
      releaseNotes:
        "- Faster Rust and TypeScript workspace diagnostics.\n- Improved multi-buffer diff editing and inline blame.",
      releaseUrl: "https://zed.dev/releases",
      icon: nativeIcons.zed,
      installPath: "/Applications/Zed.app",
      bundleId: "dev.zed.Zed",
      installSource: "macOS Application",
    },
    {
      package: "BurntSushi/ripgrep",
      provider: "github",
      name: "ripgrep",
      publisher: "Andrew Gallant",
      version: "14.1.0",
      available: "14.1.1",
      currentReleased: "2026-09-12",
      availableReleased: "2026-12-19",
      releaseNotes:
        "- Fixes PCRE2 multiline edge case on UTF-8 boundaries.\n- Verified SHA-256 release archive.",
      releaseUrl: "https://github.com/BurntSushi/ripgrep/releases/tag/14.1.1",
      icon: null,
      installPath: "/opt/homebrew/bin/rg",
      installSource: "GitHub Releases",
    },
    {
      package: "vlc",
      provider: "brew",
      name: "VLC",
      publisher: "VideoLAN",
      version: "3.0.20",
      available: "3.0.21",
      currentReleased: "2026-11-04",
      availableReleased: "2026-12-20",
      releaseNotes:
        "- Hardware-accelerated AV1 and HEVC playback fixes.\n- Updated adaptive streaming demuxers.",
      releaseUrl: "https://www.videolan.org/vlc/releases/3.0.21.html",
      icon: nativeIcons.vlc,
      installPath: "/Applications/VLC.app",
      bundleId: "org.videolan.vlc",
      installSource: "Homebrew Cask",
    },
    {
      package: "typescript",
      provider: "npm",
      name: "TypeScript",
      publisher: "Microsoft",
      version: "5.6.3",
      available: "5.7.2",
      currentReleased: "2026-10-15",
      availableReleased: "2026-12-18",
      releaseNotes:
        "- Checks for never-initialized variables.\n- Faster project startup on large monorepos.",
      releaseUrl: "https://github.com/microsoft/TypeScript/releases/tag/v5.7.2",
      icon: null,
      installPath: "~/.nvm/versions/node/v22.14.0/lib/node_modules/typescript",
      installSource: "npm",
    },
    {
      package: "cargo-nextest",
      provider: "cargo",
      name: "cargo-nextest",
      publisher: "nextest-rs",
      version: "0.9.85",
      available: "0.9.87",
      currentReleased: "2026-11-20",
      availableReleased: "2026-12-17",
      releaseNotes: "- Improved flaky test summaries and faster archive extraction.",
      releaseUrl: "https://github.com/nextest-rs/nextest/releases",
      icon: null,
      installPath: "~/.cargo/bin/cargo-nextest",
      installSource: "Cargo",
    },
    // System updates — shown in the dedicated top-level System tab
    {
      package: "macOS Sequoia 15.4-24E248",
      provider: "macos-update",
      origin: "system",
      name: "macOS Sequoia 15.4",
      publisher: "Apple",
      version: "15.3.2",
      available: "15.4",
      currentReleased: "2026-11-12",
      availableReleased: "2026-12-22",
      releaseNotes: "Security fixes and stability improvements for macOS Sequoia.",
      releaseUrl: "https://support.apple.com/en-us/100100",
      icon: null,
      installPath: "/System/Library/CoreServices",
      installSource: "macOS Software Update",
    },
    {
      package: "Safari18.4SequoiaAuto-18.4",
      provider: "macos-update",
      origin: "system",
      name: "Safari",
      publisher: "Apple",
      version: "18.3",
      available: "18.4",
      currentReleased: "2026-11-12",
      availableReleased: "2026-12-22",
      releaseNotes: "WebKit security updates and CSS Grid performance improvements.",
      releaseUrl: "https://support.apple.com/en-us/100100",
      icon: null,
      installPath: "/Applications/Safari.app",
      installSource: "macOS Software Update",
    },
    // WSL2 updates — real supported distros/managers: apt (Ubuntu), pacman (Arch), npm
    // Note: chipacabra-gui passes `icon: None` for WSL updates, so AppTile renders monogram tiles.
    {
      package: "curl",
      provider: "wsl",
      name: "curl",
      publisher: "Ubuntu",
      version: "8.5.0-2ubuntu10.4",
      available: "8.5.0-2ubuntu10.6",
      currentReleased: null,
      availableReleased: "2026-12-21",
      releaseNotes: "Security update for libcurl HTTP/2 stream handling inside Ubuntu WSL2.",
      releaseUrl: "https://ubuntu.com/security/notices",
      icon: null,
      wslDistro: "Ubuntu",
      manager: "apt",
      installPath: "/usr/bin/curl",
      installSource: "WSL2 · Ubuntu (apt)",
    },
    {
      package: "openssl",
      provider: "wsl",
      name: "openssl",
      publisher: "Ubuntu",
      version: "3.0.13-0ubuntu3.4",
      available: "3.0.13-0ubuntu3.5",
      currentReleased: null,
      availableReleased: "2026-12-20",
      releaseNotes: "TLS certificate validation hardening inside Ubuntu WSL2.",
      releaseUrl: "https://ubuntu.com/security/notices",
      icon: null,
      wslDistro: "Ubuntu",
      manager: "apt",
      installPath: "/usr/bin/openssl",
      installSource: "WSL2 · Ubuntu (apt)",
    },
    {
      package: "typescript",
      provider: "wsl",
      name: "typescript",
      publisher: "npm",
      version: "5.6.3",
      available: "5.7.2",
      currentReleased: null,
      availableReleased: "2026-12-18",
      releaseNotes: "Global npm package inside Ubuntu WSL2 (Node v22.14.0).",
      releaseUrl: "https://www.npmjs.com/package/typescript",
      icon: null,
      wslDistro: "Ubuntu",
      manager: "npm",
      target: "v22.14.0",
      installPath: "~/.nvm/versions/node/v22.14.0/lib/node_modules/typescript",
      installSource: "WSL2 · Ubuntu (npm)",
    },
    {
      package: "neovim",
      provider: "wsl",
      name: "neovim",
      publisher: "Arch Linux",
      version: "0.10.2-1",
      available: "0.10.3-1",
      currentReleased: null,
      availableReleased: "2026-12-22",
      releaseNotes: "Tree-sitter parser updates and LSP inlay-hint stability fixes.",
      releaseUrl: "https://github.com/neovim/neovim/releases/tag/v0.10.3",
      icon: null,
      wslDistro: "Arch",
      manager: "pacman",
      installPath: "/usr/bin/nvim",
      installSource: "WSL2 · Arch (pacman)",
    },
    {
      package: "ripgrep",
      provider: "wsl",
      name: "ripgrep",
      publisher: "Arch Linux",
      version: "14.1.0-1",
      available: "14.1.1-1",
      currentReleased: null,
      availableReleased: "2026-12-19",
      releaseNotes: "Updated ripgrep binary package in Arch extra repository.",
      releaseUrl: "https://archlinux.org/packages/extra/x86_64/ripgrep/",
      icon: null,
      wslDistro: "Arch",
      manager: "pacman",
      installPath: "/usr/bin/rg",
      installSource: "WSL2 · Arch (pacman)",
    },
  ];

  const skipped = [
    {
      package: "google-chrome",
      provider: "brew",
      name: "Google Chrome",
      publisher: "Google LLC",
      version: "158.0.8100.92",
      available: "159.0.8154.113",
      currentReleased: "2026-11-22",
      availableReleased: "2026-12-16",
      releaseNotes: "Skipped until browser extensions are verified.",
      releaseUrl: "https://chromereleases.googleblog.com/",
      icon: nativeIcons.chrome,
      installPath: "/Applications/Google Chrome.app",
      bundleId: "com.google.Chrome",
      installSource: "Homebrew Cask",
    },
  ];

  const upToDate = [
    {
      key: "brew:bitwarden",
      name: "Bitwarden",
      publisher: "Bitwarden Inc.",
      version: "2026.11.0",
      provider: "brew",
      source: "bitwarden",
      icon: nativeIcons.bitwarden,
      installPath: "/Applications/Bitwarden.app",
      bundleId: "com.bitwarden.desktop",
      installSource: "Homebrew Cask",
    },
    {
      key: "appstore:telegram",
      name: "Telegram",
      publisher: "Telegram Messenger LLP",
      version: "13.3.0",
      provider: "appstore",
      source: "747648890",
      icon: nativeIcons.telegram,
      installPath: "/Applications/Telegram.app",
      bundleId: "ru.keepcoder.Telegram",
      installSource: "Mac App Store",
    },
    {
      key: "sparkle:org.p0deje.Maccy",
      name: "Maccy",
      publisher: "Alex Rodionov",
      version: "2.8.0",
      provider: "sparkle",
      source: "org.p0deje.Maccy",
      icon: nativeIcons.maccy,
      installPath: "/Applications/Maccy.app",
      bundleId: "org.p0deje.Maccy",
      installSource: "macOS Application",
    },
    {
      key: "brew:keka",
      name: "Keka",
      publisher: "aONe",
      version: "1.6.8",
      provider: "brew",
      source: "keka",
      icon: nativeIcons.keka,
      installPath: "/Applications/Keka.app",
      bundleId: "com.aone.keka",
      installSource: "Homebrew Cask",
    },
    {
      key: "cargo:bat",
      name: "bat",
      publisher: "sharkdp",
      version: "0.24.0",
      provider: "cargo",
      source: "bat",
      icon: null,
      installPath: "~/.cargo/bin/bat",
      installSource: "Cargo",
    },
    {
      key: "pipx:ruff",
      name: "ruff",
      publisher: "Astral",
      version: "0.8.4",
      provider: "pipx",
      source: "ruff",
      icon: null,
      installPath: "~/.local/bin/ruff",
      installSource: "pipx",
    },
  ];

  const wslApps = [
    {
      key: "wsl:Ubuntu:apt:git",
      name: "git",
      package: "git",
      distro: "Ubuntu",
      manager: "apt",
      version: "2.43.0-1",
    },
    {
      key: "wsl:Ubuntu:npm:pnpm",
      name: "pnpm",
      package: "pnpm",
      distro: "Ubuntu",
      manager: "npm",
      target: "v22.14.0",
      version: "9.15.0",
    },
    {
      key: "wsl:Arch:pacman:fd",
      name: "fd",
      package: "fd",
      distro: "Arch",
      manager: "pacman",
      version: "10.2.0-1",
    },
  ];

  const unmanaged = [
    {
      name: "AppCleaner",
      reason: "No Homebrew, Mac App Store or Sparkle source metadata and no profile rule matches this application.",
      reasonMessage: {
        key: "reason.macosDefault",
        fallback: "No Homebrew, Mac App Store or Sparkle source metadata and no profile rule matches this application.",
      },
      version: "3.7.0",
      publisher: "FreeMacSoft",
      installPath: "/Applications/AppCleaner.app",
      icon: nativeIcons.appcleaner,
    },
    {
      name: "Blender Portable",
      reason: "Not listed by winget or the Microsoft Store and no profile rule matches this application. Use Find source to search for a source.",
      reasonMessage: {
        key: "reason.windowsDefault",
        fallback: "Not listed by winget or the Microsoft Store and no profile rule matches this application. Use Find source to search for a source.",
      },
      version: "4.3.1",
      publisher: "Blender Foundation",
      installPath: "C:\\Tools\\Blender",
      icon: null,
    },
  ];

  const leftovers = [
    {
      id: "leftover:orphaned-app-1",
      kind: "orphanedApp",
      name: "Old Postman Agent",
      detail: "Uninstall entry left behind; C:\\Users\\alex\\AppData\\Local\\PostmanAgent is gone",
      detailMessage: {
        key: "leftover.detail.uninstallEntryPath",
        params: { path: "C:\\Users\\alex\\AppData\\Local\\PostmanAgent" },
        fallback: "Uninstall entry left behind; its files are gone",
      },
      path: "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PostmanAgent",
      reason: "The uninstall entry remains but its recorded files no longer exist",
      reasonMessage: {
        key: "leftover.reason.orphanedApp",
        fallback: "The uninstall entry remains but its recorded files no longer exist",
      },
      sizeBytes: 184 * 1024 * 1024,
      risk: "safe",
    },
    {
      id: "leftover:autostart-1",
      kind: "orphanedAutostart",
      name: "com.adobe.GC.Invoker-1.0.plist",
      detail: "~/Library/LaunchAgents/com.adobe.GC.Invoker-1.0.plist runs missing program AdobeGCClient",
      detailMessage: {
        key: "leftover.detail.autostartLaunchd",
        params: {
          path: "~/Library/LaunchAgents/com.adobe.GC.Invoker-1.0.plist",
          program: "/Library/Application Support/Adobe/AdobeGCClient",
        },
        fallback: "LaunchAgent runs missing program",
      },
      path: "~/Library/LaunchAgents/com.adobe.GC.Invoker-1.0.plist",
      reason: "Autostart program does not exist: AdobeGCClient",
      reasonMessage: {
        key: "leftover.reason.autostart",
        params: { program: "/Library/Application Support/Adobe/AdobeGCClient" },
        fallback: "Autostart program does not exist",
      },
      sizeBytes: 12 * 1024,
      risk: "safe",
    },
    {
      id: "leftover:wsl-config-1",
      kind: "wslResidualConfig",
      name: "postgresql-15",
      detail: "WSL Ubuntu (apt) · Configuration files left behind after the package was removed",
      detailMessage: {
        key: "leftover.detail.wslConfig",
        params: { distro: "Ubuntu", manager: "apt" },
        fallback: "WSL Ubuntu (apt) · Configuration files left behind",
      },
      path: "/etc/postgresql/15",
      reason: "WSL Ubuntu: apt reports postgresql-15 as a removed package with configuration files left behind",
      reasonMessage: {
        key: "leftover.reason.wslConfig",
        params: { distro: "Ubuntu", manager: "apt", package: "postgresql-15" },
        fallback: "Removed package with configuration files left behind",
      },
      sizeBytes: 14 * 1024 * 1024,
      risk: "safe",
    },
    {
      id: "leftover:orphan-data-1",
      kind: "orphanedData",
      name: "com.figma.Desktop",
      detail: "No installed application owns ~/Library/Caches/com.figma.Desktop",
      detailMessage: {
        key: "leftover.detail.orphanData",
        params: { path: "~/Library/Caches/com.figma.Desktop" },
        fallback: "No installed application owns ~/Library/Caches/com.figma.Desktop",
      },
      path: "~/Library/Caches/com.figma.Desktop",
      reason: "Folder name looks like bundle id com.figma.Desktop, which no installed app uses",
      reasonMessage: {
        key: "leftover.reason.orphanData",
        params: { bundle: "com.figma.Desktop" },
        fallback: "Folder name looks like an unused bundle id",
      },
      sizeBytes: 412 * 1024 * 1024,
      risk: "review",
    },
  ];

  const maintenance = [
    {
      id: "brew.cleanup",
      provider: "brew",
      target: null,
      kind: "old",
      titleKey: "maintenance.brew.cleanup.title",
      descriptionKey: "maintenance.brew.cleanup.desc",
      command: "brew cleanup --prune=all",
      paths: ["~/Library/Caches/Homebrew"],
      sizeBytes: 842 * 1024 * 1024,
      requiresAdmin: false,
    },
    {
      id: "cargo.cache",
      provider: "cargo",
      target: null,
      kind: "cache",
      titleKey: "maintenance.cargo.cache.title",
      descriptionKey: "maintenance.cargo.cache.desc",
      command: null,
      paths: ["~/.cargo/registry/cache"],
      sizeBytes: 615 * 1024 * 1024,
      requiresAdmin: false,
    },
    {
      id: "npm.cache",
      provider: "npm",
      target: null,
      kind: "cache",
      titleKey: "maintenance.npm.cache.title",
      descriptionKey: "maintenance.npm.cache.desc",
      command: "npm cache clean --force",
      paths: ["~/.npm/_cacache"],
      sizeBytes: 328 * 1024 * 1024,
      requiresAdmin: false,
    },
    {
      id: "storage.browser-caches",
      provider: "storage",
      target: null,
      kind: "cache",
      titleKey: "maintenance.storage.browser-caches.title",
      descriptionKey: "maintenance.storage.browser-caches.desc",
      command: null,
      paths: ["~/Library/Caches/Google/Chrome"],
      sizeBytes: 1180 * 1024 * 1024,
      requiresAdmin: false,
    },
  ];

  const doctor = [
    {
      id: "cache",
      label: "Cache directory",
      labelMessage: { key: "doctor.check.cache", fallback: "Cache directory" },
      status: "ok",
      detail: "~/.cache/chipacabra",
    },
    {
      id: "github-token",
      label: "GitHub account",
      labelMessage: { key: "doctor.check.github-token", fallback: "GitHub account" },
      status: "ok",
      detail: "signed in as @xopoiii (Keychain); 4972/5000 API requests left",
      detailMessage: {
        key: "doctor.detail.signedIn",
        params: { login: "xopoiii", source: "Keychain", quota: "; 4972/5000" },
        fallback: "signed in as @xopoiii (Keychain)",
      },
    },
    {
      id: "brew",
      label: "Homebrew",
      labelMessage: { key: "doctor.check.brew", fallback: "Homebrew" },
      status: "ok",
      detail: "Homebrew 4.4.12",
    },
    {
      id: "wsl",
      label: "WSL",
      labelMessage: { key: "doctor.check.wsl", fallback: "WSL" },
      status: "ok",
      detail: "Ubuntu, Arch",
    },
  ];

  const history = [
    {
      timestamp: 1766472000,
      action: "install",
      name: "Zed",
      package: "dev.zed.Zed",
      ok: true,
      detail: "updated 1.32.4 -> 1.33.0 in 14s",
      detailMessage: {
        key: "history.detail.updatedVersion",
        params: { from: "1.32.4", to: "1.33.0", seconds: "14" },
        fallback: "updated 1.32.4 -> 1.33.0 in 14s",
      },
    },
    {
      timestamp: 1766474200,
      action: "install",
      name: "Bitwarden",
      package: "bitwarden",
      ok: true,
      detail: "updated 2026.10.2 -> 2026.11.0 in 9s",
      detailMessage: {
        key: "history.detail.updatedVersion",
        params: { from: "2026.10.2", to: "2026.11.0", seconds: "9" },
        fallback: "updated 2026.10.2 -> 2026.11.0 in 9s",
      },
    },
    {
      timestamp: 1766476500,
      action: "cleanup",
      name: "Old Slack helper & cache",
      package: null,
      ok: true,
      detail: "removed 3 item(s)",
      detailMessage: {
        key: "history.detail.cleanupRemoved",
        params: { count: "3" },
        fallback: "removed 3 item(s)",
      },
    },
  ];

  const quarantine = [
    {
      id: "20261223-101500-slack-cache",
      createdAt: 1766476500,
      label: "Old Slack helper & cache",
      items: [{ kind: "file", original: "~/Library/Caches/com.tinyspeck.slackmacgap", stored: "000" }],
    },
  ];

  const githubStatus = {
    authenticated: true,
    login: "xopoiii",
    source: "Keychain",
    rateLimit: 5000,
    remaining: 4972,
    resetAt: 1766483600,
    error: null,
  };

  const syncInfo = {
    gistId: "a8c4e91f2b0d73c1e5",
    lastSync: {
      at: 1766479200,
      added: 2,
      updated: 1,
      removed: 0,
      rules: 14,
    },
  };

  const touchIdStatus = {
    available: true,
    enabled: true,
  };

  return {
    check: {
      updates,
      skipped,
      upToDate,
      errors: [],
      leftovers,
      unmanaged,
      wslApps,
      syncError: null,
      checkId: 1,
      wslPending: false,
    },
    maintenance,
    doctor,
    history,
    quarantine,
    githubStatus,
    syncInfo,
    touchIdStatus,
  };
}
