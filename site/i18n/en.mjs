// English interface strings for the documentation site. The Russian mirror lives in
// `ru.mjs` and the Chinese mirror in `zh.mjs`; the generator reads all three and
// `astro.config.mjs` reads the locale labels.
export const en = {
  localeLabel: 'English',
  groups: {
    start: 'Start',
    guides: 'Guides',
    reference: 'Reference',
  },
  pages: {
    overview: 'Overview',
    docs: 'Documentation',
    cli: 'CLI and TUI',
    profile: 'Profile (apps.toml)',
    providers: 'Scanning and providers',
    gui: 'Desktop GUI and uninstall',
    wsl: 'WSL2 updates',
    security: 'Security and trust',
    development: 'Building and development',
    faq: 'FAQ',
  },
  descriptions: {
    overview:
      'A personal-first software updater for Windows, macOS and Linux: scans installed software, verifies installers and applies updates from CLI, TUI and GUI.',
    docs: 'The documentation table of contents: CLI, profile, providers, GUI, WSL2, security, development and FAQ.',
    cli: 'The cpc commands, output formats, the TUI key map and operation logs.',
    profile: 'The private apps.toml profile: fields, pinning, asset selection, silent arguments, SHA-256 and learn.',
    providers:
      'What the scanners find and how winget, WSL2, Homebrew, Mac App Store, Sparkle and GitHub Releases check and verify updates.',
    gui: 'The Tauri/Solid desktop window, its WSL section, uninstall previews and the Leftovers cleanup.',
    wsl: 'WSL2 distribution discovery, apt, dnf, pacman and zypper upgrades as root, and partial error handling.',
    security: 'Installer verification, temporary files, profiles as executable input, and vulnerability reporting.',
    development: 'Building, tests, lint gates, the project layout and the hard rules of the codebase.',
    faq: 'Platforms, signed releases, crates.io versions, profiles, verification and WSL questions.',
  },
};
