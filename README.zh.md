# <img src="crates/chipacabra-gui/icons/icon.svg" width="40" height="40" alt="chipacabra 图标" align="absmiddle">&nbsp;chipacabra

[English](README.md) · [Русский](README.ru.md) · 简体中文

[![文档](https://img.shields.io/badge/docs-xopoiii.github.io%2Fchipacabra-a45a1a?style=flat-square)](https://xopoiii.github.io/chipacabra/zh/)
[![版本](https://img.shields.io/badge/version-0.22.0-61afef?style=flat-square)](CHANGELOG.zh.md)
[![许可证](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-50a14f?style=flat-square)](LICENSE-MIT)

**面向 Windows、macOS 和 Linux 的个人优先软件更新工具。** 扫描真正已安装的软件，检查你已经在用的更新来源，在运行前验证每个安装程序，并通过 CLI（`cpc`）、交互式 TUI 或桌面 GUI 应用更新。

> [!NOTE]
> 这是 [@Xopoiii](https://github.com/Xopoiii) 的个人项目，首先为自己的机器而做。不承诺支持，暂不提供签名二进制包——桌面应用和 CLI 的预编译归档会发布到 GitHub Releases，也可照旧从源码构建；请谨慎使用。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/gui-overview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/zh/gui-overview-light.png">
    <img src="docs/screenshots/zh/gui-overview-dark.png" width="840" alt="chipacabra 桌面 GUI — 更新与检查器">
  </picture>
  <br>
  <sub>桌面 GUI（One Dark / One Light）— 三栏布局，支持原生应用图标、发布说明和软件包检查器</sub>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/tui-overview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/zh/tui-overview-light.png">
    <img src="docs/screenshots/zh/tui-overview-dark.png" width="840" alt="chipacabra 交互式 TUI — 更新与实时检查器">
  </picture>
  <br>
  <sub>交互式 TUI（<code>cpc tui</code>）— 自适应三栏终端界面，支持鼠标与键盘操作、实时检查器及 Terminal / One Dark / One Light 主题</sub>
</p>

<details>
<summary>更多截图 — 浅色主题、WSL2、残留清理、应用列表与 TUI 界面</summary>
<br>
<p align="center">
  <img src="docs/screenshots/zh/gui-overview-light.png" width="48%" alt="桌面 GUI — One Light 浅色主题">
  <img src="docs/screenshots/zh/gui-wsl2.png" width="48%" alt="桌面 GUI — WSL2 发行版更新">
  <br>
  <sub>GUI · One Light 浅色主题 &nbsp;·&nbsp; GUI · WSL2 发行版（<code>apt</code>、<code>pacman</code>、全局语言生态）</sub>
</p>
<p align="center">
  <img src="docs/screenshots/zh/gui-cleanup.png" width="48%" alt="桌面 GUI — 残留清理与来源缓存维护">
  <img src="docs/screenshots/zh/gui-apps.png" width="48%" alt="桌面 GUI — 应用列表、WSL2 与查找来源">
  <br>
  <sub>GUI · 残留清理、隔离区撤销与来源缓存 &nbsp;·&nbsp; GUI · 已最新、WSL2 与无来源应用（<code>查找来源</code>）</sub>
</p>
<p align="center">
  <img src="docs/screenshots/zh/tui-cleanup.png" width="48%" alt="交互式 TUI — 残留清理与维护">
  <img src="docs/screenshots/zh/tui-apps.png" width="48%" alt="交互式 TUI — 应用列表与检查器">
  <br>
  <sub>TUI · 残留清理与来源维护 &nbsp;·&nbsp; TUI · 应用分类视图与实时检查器</sub>
</p>
</details>

## 核心特性

- **真实清点与多来源检查** — 扫描 Windows、macOS 和 Linux 上实际安装的应用，检查 `winget`、`roblox`、Scoop、Chocolatey、Microsoft Store、Windows Update 驱动、Homebrew、MacPorts、Mac App Store、Sparkle、GitHub Releases、WSL2 发行版、Linux 发行版软件包（`apt`、`dnf`、`pacman`、`zypper`）、Flatpak、Snap 及全局语言生态（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）。参见 [扫描、更新来源与验证](docs/zh/providers.md) 与 [WSL2 更新](docs/zh/wsl.md)。
- **安装前严格验证** — Windows 上验证 SHA-256 和 Authenticode；macOS 上验证 codesign、Gatekeeper 和 Sparkle EdDSA；Linux 上要求 SHA-256。发行版软件包依赖其仓库签名。无法验证的文件一律拒绝运行。参见 [安全与信任](docs/zh/security.md)。
- **安全卸载与残留清理** — 卸载前预览残留项，清理文件移入隔离区支持撤销（`cpc undo`），并检测孤立卸载条目、损坏快捷方式、自启动项和 WSL 残留（`cpc leftovers`）。
- **定时任务与配置同步** — 支持每日定时检查（`cpc schedule`）、环境诊断（`cpc doctor`）、操作历史（`cpc history`），以及通过本地路径或私有 GitHub Gist 同步 `apps.toml`（`cpc sync`）。

## 快速开始

用一条命令安装最新的 chipacabra 桌面应用和 `cpc` CLI。

macOS 和 Linux：

```sh
curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh
```

Windows（PowerShell）：

```powershell
irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex
```

安装脚本会在安装前用 `SHA256SUMS` 校验两个归档。macOS 上会把 `chipacabra.app` 装到
`/Applications`（当 `/Applications` 不可写时使用 `~/Applications`），把 `cpc` 装到
`~/.local/bin`。Linux 上会把 `cpc` 和桌面应用装到 `~/.local/bin`，并在 `~/.local/share/applications` 添加桌面条目。Windows 上会为当前用户安装桌面应用并创建开始菜单和桌面快捷方式，把
`cpc.exe` 装到 `%LOCALAPPDATA%\Programs\chipacabra`（并加入用户 `PATH`）。安装完成后，
脚本会询问要启动桌面应用、`cpc tui` 还是什么都不启动。要固定版本或更换目录，请设置
`CHIPACABRA_VERSION=vX.Y.Z`、`CHIPACABRA_INSTALL_DIR`、`CHIPACABRA_APP_DIR`（macOS）或
`CHIPACABRA_LAUNCH=gui|tui|none`；`CHIPACABRA_NO_LAUNCH=1` 可跳过询问。若想先检查脚本，
可先把它下载为文件再运行。

也可以从 [GitHub Releases](https://github.com/Xopoiii/chipacabra/releases) 手动下载预编译归档：

| 归档 | 平台 |
| --- | --- |
| `cpc-x86_64-pc-windows-msvc.zip` | Windows x64 CLI（`cpc.exe`） |
| `chipacabra-gui-x86_64-pc-windows-msvc-setup.exe` | Windows x64 桌面应用 |
| `cpc-aarch64-apple-darwin.tar.gz` | macOS Apple Silicon CLI（`cpc`） |
| `chipacabra-gui-aarch64-apple-darwin.tar.gz` | macOS Apple Silicon 桌面应用（`chipacabra.app`） |
| `cpc-x86_64-apple-darwin.tar.gz` | macOS Intel CLI（`cpc`） |
| `chipacabra-gui-x86_64-apple-darwin.tar.gz` | macOS Intel 桌面应用（`chipacabra.app`） |
| `cpc-x86_64-unknown-linux-gnu.tar.gz` | Linux x64 CLI（`cpc`） |
| `chipacabra-gui-x86_64-unknown-linux-gnu.tar.gz` | Linux x64 桌面应用 |
| `chipacabra-gui-x86_64-unknown-linux-gnu.deb` | Linux x64 桌面应用（`.deb`） |

解压前请将每个归档哈希与 `SHA256SUMS` 中对应行比对。归档、安装程序、校验和及安装脚本
带有 GitHub 构建来源证明（`gh attestation verify <archive> --repo Xopoiii/chipacabra`）。
它们尚未代码签名或公证，因此 SmartScreen 和 Gatekeeper 可能会提示警告；macOS 应用仅有
ad-hoc 签名，Linux 归档和 `.deb` 包也未签名。

从源码构建需要 **Rust 1.98+**（桌面 GUI 另需 **Node.js 22.12+**）。

```sh
# 从源码安装 CLI（`cpc`）
cargo install --path crates/chipacabra-cli

cpc scan                  # 列出已安装应用
cpc check                 # 检查所有来源的更新
cpc tui                   # 交互式更新界面
cpc upgrade --all         # 安装所有可用更新
cpc learn "Krita"         # 搜索并添加 GitHub/包管理器来源
```

**桌面 GUI**（Tauri v2 + SolidJS 2）：

```sh
cd crates/chipacabra-gui/ui && npm install && cd ..
./ui/node_modules/.bin/tauri dev     # Windows: ui\node_modules\.bin\tauri.cmd dev
```

私有机器规则保存在已被 git 忽略的 `apps.toml` 中（示例见 [`configs/apps.example.toml`](configs/apps.example.toml)）。

## 文档

完整的英文、俄文和简体中文文档发布于 **[xopoiii.github.io/chipacabra/zh/](https://xopoiii.github.io/chipacabra/zh/)**：

| 指南 | 内容 |
| --- | --- |
| [CLI 与 TUI](docs/zh/cli.md) | `cpc` 命令、参数、TUI 快捷键、定时任务与日志 |
| [桌面 GUI 与卸载](docs/zh/gui.md) | 窗口布局、检查器、Settings/Gist 同步、卸载预览与残留清理 |
| [配置文件 (`apps.toml`)](docs/zh/profile.md) | 规则字段、版本固定、安装包筛选与 `learn` 合并 |
| [来源与验证](docs/zh/providers.md) | 扫描器、支持的更新来源、签名与 SHA-256 校验 |
| [WSL2 更新](docs/zh/wsl.md) | 发行版发现、系统包管理器、WSL 语言生态与 GitHub 规则 |
| [安全与信任](docs/zh/security.md) | 验证策略、威胁模型与 [`SECURITY.md`](SECURITY.md) |
| [构建与开发](docs/zh/development.md) | 目录结构、构建、测试与 lint 检查 |
| [FAQ](docs/zh/faq.md) | 支持平台、发布方式、crates.io 与常见问题 |

另见：[文档目录](docs/zh/README.md) · [更新日志](CHANGELOG.zh.md) · [发布说明](RELEASE_NOTES.zh.md)

## 许可证

采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双重许可。
