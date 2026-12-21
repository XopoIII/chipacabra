# chipacabra

[English](README.md) · [Русский](README.ru.md) · 简体中文

[![文档](https://img.shields.io/badge/docs-xopoiii.github.io%2Fchipacabra-a45a1a?style=flat-square)](https://xopoiii.github.io/chipacabra/zh/)

**面向 Windows 和 macOS 的个人优先软件更新工具。** 它扫描真正已安装的软件，检查你已经在用的更新来源，在运行前验证每个安装程序，并从 CLI、交互式 TUI 或桌面 GUI 应用你选择的更新。

> [!NOTE]
> 这是 [@Xopoiii](https://github.com/Xopoiii) 的个人项目，首先为我自己的机器而做。不承诺支持、不承诺路线图，也还没有签名的公开发布版本。请谨慎使用。

## 截图

<p align="center">
  <img src="docs/screenshots/overview.png" width="285" alt="更新列表">
  <img src="docs/screenshots/search.png" width="285" alt="筛选旁的搜索">
  <br>
  <sub>更新列表 · 筛选旁的搜索</sub>
</p>
<p align="center">
  <img src="docs/screenshots/wsl2.png" width="285" alt="WSL2 软件包更新">
  <img src="docs/screenshots/leftovers.png" width="285" alt="残留清理">
  <br>
  <sub>WSL2 软件包更新 · 残留清理</sub>
</p>
<p align="center">
  <img src="docs/screenshots/loading.png" width="570" alt="检查进度">
  <br>
  <sub>全宽检查进度，显示实际阶段和百分比</sub>
</p>

## 功能

- **扫描真正安装的内容。** Windows 上：Uninstall 注册表（HKLM/HKCU，64 位和 32 位视图）、常见安装目录以及 AppX/MSIX 包。macOS 上：磁盘上的 `.app` 包、Spotlight 和 `system_profiler` 的结果，以及 Homebrew cask、formula 和安装收据（`pkgutil`）。
- **检查你已经在用的更新来源。** Windows 上：`winget`、Roblox Player 和 Studio（`roblox`）、Scoop、Chocolatey、Microsoft Store（`winget --source msstore`）、Windows Update 驱动、GitHub Releases，以及 WSL2 发行版内的软件包（`apt`、`dnf`、`pacman`、`zypper`、包括每个 nvm Node 版本的全局 npm 包、通过 nvm 安装的 Node、Cargo、pip/pipx、RubyGems、Go 工具和 GitHub Releases 规则）。macOS 上：Homebrew、MacPorts、Mac App Store（iTunes Search API）、Sparkle appcast、GitHub Releases，以及相同的语言生态（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）。
- **只显示一个更新列表。** 显示已安装版本和可用版本、来源已知时的发布日期和更新说明、GUI 中的原生应用图标，并对选中的更新只执行一次操作，还支持跳过一个版本以及在关闭阻塞应用后重试。没有来源覆盖的应用会单独列出，并提供 **Find source** / `cpc learn` 流程。
- **按需定时运行。** `cpc schedule enable --at 03:30 --mode notify` 每天检查并发送系统通知；`--mode auto` 只安装标记了 `auto = true` 的规则，并照常验证签名/SHA。`cpc doctor` 检查工具、令牌、缓存、上次检查和计划任务；`cpc history` 显示操作历史。
- **运行前验证每个安装程序。** Windows 上做 SHA-256 和 Authenticode 验证；macOS 上做 codesign、Gatekeeper 和 Sparkle EdDSA 签名验证。无法验证的文件会被拒绝并说明原因。
- **安全地清理卸载残留。** 将应用及其残留（注册表键、安全根目录内的安装目录、临时文件和快捷方式）移入隔离区，带 `manifest.json` 和 `.reg` 导出；`cpc undo` 可恢复上次清理。孤立的卸载条目、损坏的快捷方式、WSL 包以及指向不存在程序的自动启动项都会显示原因、大小和风险等级（`cpc leftovers`）。

## 快速开始

需要 Rust 1.98 或更高版本。在代码检出目录中：

```sh
cargo build --release
./target/release/cpc --help
```

或者从源码安装 `cpc` 命令：

```sh
cargo install --path crates/chipacabra-cli
```

`cargo install chipacabra-cli` 也可以通过 crates.io 安装，但已发布的 crate 可能落后于仓库。详情见 [FAQ](docs/zh/faq.md)。

```sh
cpc scan                                # 列出已安装的应用
cpc check                               # 检查所有已配置来源的更新
cpc tui                                 # 交互式选择并安装更新
cpc upgrade --id 7zip.7zip              # 安装一个更新
cpc upgrade --all                       # 安装所有可用更新
cpc learn "Krita"                       # 在 GitHub 上搜索应用的仓库
cpc learn "Krita" KDE/krita --asset=-setup.exe
```

在检出目录中也可以使用 `cargo run -- <命令>`。`--profile <路径>` 可以指定另一个配置文件而不是 `apps.toml`。

## 配置文件

规则保存在私有的 `apps.toml` 中（示例见 [`configs/apps.example.toml`](configs/apps.example.toml)）；它描述你的机器，已被 git 忽略。能够自行发现软件包的来源（`winget`、`roblox`、`wsl`、`brew`、`appstore`、`sparkle`）和语言生态（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）不需要规则；`github` 规则将已安装的应用（或带有 `distro` 的 WSL 生态包）映射到仓库，并可选地固定版本、选择安装包、传入静默参数或要求 SHA-256：

```toml
[[apps]]
name = "ripgrep"
provider = "github"
id = "BurntSushi/ripgrep"
asset = "-x86_64-pc-windows-msvc.zip"
```

完整字段说明和 `learn` 的合并规则见 [配置文件](docs/zh/profile.md)。

## 桌面 GUI

基于 Tauri v2 + SolidJS 的 GUI 跟随系统的浅色/深色主题，视觉上参考 Windows 11 开始菜单。更新以行显示，包含已安装版本、可用版本、发布日期和原生图标；WSL2 发行版内的更新按发行版单独显示在默认折叠的区域中，并带有自己的更新按钮。卸载操作会先预览所有残留：Windows 上显示卸载命令和清理计划，macOS 上显示缓存、偏好设置、容器、launch agents/daemons、安装收据、临时文件和隐私权限。孤立的卸载条目和损坏的快捷方式显示在 Leftovers 区域中供清理。应用还驻留在系统托盘/菜单栏中，显示实时更新计数和 **Quit chipacabra** 菜单项；关闭窗口时它会隐藏到托盘。

需要 Node.js 22.12 或更高版本：

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # 开发（macOS / Linux / Git Bash）
./ui/node_modules/.bin/tauri build      # macOS .app，输出到 target/release/bundle/macos
```

在 Windows 的 cmd 或 PowerShell 中使用 `ui\node_modules\.bin\tauri.cmd dev`。macOS 上的窗口使用原生 overlay 标题栏。GUI 会先读取本地 `apps.toml`，否则读取 `~/Library/Application Support/dev.chipacabra.gui/apps.toml`（适合从 Finder 启动的打包应用）。完整说明见 [桌面 GUI 与卸载](docs/zh/gui.md)。

## 安全

chipacabra 会运行安装程序，因此其能力等同于下载器。每个下载的安装程序必须通过 SHA-256（当已知校验和时），然后通过平台签名验证；无法验证的文件会被删除并拒绝运行。从别人仓库拿到的配置文件是可执行输入：请像对待代码一样对待它。参见 [安全与信任](docs/zh/security.md) 和 [`SECURITY.md`](SECURITY.md)。

## 状态

早期阶段。Windows 和 macOS 扫描器、`winget`、`roblox`、`wsl`、`brew`、Mac App Store、Sparkle 和 GitHub Releases 来源、语言生态来源（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）、TUI 以及 Tauri/Solid GUI 均可工作。构建产物尚未代码签名或公证，GitHub 发布也不附带二进制文件——请从源码构建。

## 文档

完整文档提供英文、俄文和简体中文版本：<https://xopoiii.github.io/chipacabra/zh/>，仓库中也有：

- [文档目录](docs/zh/README.md)
- [CLI 和 TUI](docs/zh/cli.md)
- [配置文件 (`apps.toml`)](docs/zh/profile.md)
- [扫描、更新来源与验证](docs/zh/providers.md)
- [桌面 GUI 与卸载](docs/zh/gui.md)
- [WSL2 更新](docs/zh/wsl.md)
- [安全与信任](docs/zh/security.md)
- [构建与开发](docs/zh/development.md)
- [FAQ](docs/zh/faq.md)
- [更新日志](CHANGELOG.zh.md)
- [发布说明](RELEASE_NOTES.zh.md)

## 构建

需要 Rust 1.98 或更高版本：

```sh
cargo build
cargo test
```

GUI、其测试以及所有 lint 检查见 [构建与开发](docs/zh/development.md)。

## 目录结构

```
crates/chipacabra-core    # 扫描、匹配、来源、配置文件
crates/chipacabra-cli     # `cpc` 二进制
crates/chipacabra-gui     # Tauri v2 宿主 + `ui/` 中的 SolidJS 2 前端
configs/apps.example.toml # 示例配置；真实的 apps.toml 保持私有
docs/                     # 文档（en、ru、zh）
site/                     # 文档站点（Astro Starlight）
```

## 许可证

MIT OR Apache-2.0。参见 `LICENSE-MIT` 和 `LICENSE-APACHE`。
