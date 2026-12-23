// Simplified Chinese interface strings for the documentation site. This is a translation
// mirror of `en.mjs`: a language is named in its own language, and navigation labels are
// part of the translated text, not of the code.
export const zh = {
  localeLabel: '简体中文',
  groups: {
    start: '开始',
    guides: '指南',
    reference: '参考',
  },
  pages: {
    overview: '概览',
    docs: '文档',
    cli: 'CLI 和 TUI',
    profile: '配置文件 (apps.toml)',
    providers: '扫描与更新来源',
    gui: '桌面 GUI 与卸载',
    wsl: 'WSL2 更新',
    security: '安全与信任',
    development: '构建与开发',
    faq: 'FAQ',
  },
  descriptions: {
    overview:
      '面向 Windows、macOS 和 Linux 的个人优先软件更新工具：扫描已安装软件，验证安装程序，并从 CLI、TUI 和 GUI 应用更新。',
    docs: '文档目录：CLI、配置文件、更新来源、GUI、WSL2、安全、开发与 FAQ。',
    cli: 'cpc 命令、输出格式、TUI 按键和操作日志。',
    profile: '私有 apps.toml 配置文件：字段、固定版本、安装包选择、静默参数、SHA-256 与 learn。',
    providers:
      '扫描器发现的内容，以及 winget、WSL2、Homebrew、Mac App Store、Sparkle 和 GitHub Releases 如何检查和验证更新。',
    gui: 'Tauri/Solid 桌面窗口、WSL 区域、卸载预览以及 Leftovers 清理。',
    wsl: 'WSL2 发行版发现、以 root 升级 apt、dnf、pacman 和 zypper，以及部分错误处理。',
    security: '安装程序验证、临时文件、作为可执行输入的配置文件，以及漏洞报告。',
    development: '构建、测试、lint 检查、项目结构和代码库的硬性规则。',
    faq: '平台、签名发布、crates.io 版本、配置文件、验证和 WSL 问题。',
  },
};
