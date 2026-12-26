# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文

## chipacabra v0.22.0

全新像素风 Chupacabra 吉祥物，并支持在 GUI、TUI、托盘和 CLI 中切换图标颜色。

### 主要更新

- **像素风 Chupacabra 吉祥物：** 统一的 `13x12` 像素矩阵按各平台规范生成清晰的桌面应用图标（macOS `.icns` `824/1024` 圆角矩形，Windows/Linux `.ico` 与 PNG `896/1024`）、GUI 与文档站点 SVG，以及终端半块像素图。
- **全局可选图标颜色：** 在 GUI 或 TUI 设置中切换 `自动`（跟随明暗主题的单色）、`薄荷绿`、`珊瑚橙` 或 `电光蓝`，实时同步更新 GUI 侧栏、macOS 程序坞与菜单栏、Windows/Linux 托盘与窗口图标、TUI 侧栏及 CLI 横幅。
- **终端像素渲染：** `cpc tui`、`cpc` 和 `cpc doctor` 直接在终端中以真彩色、16 色 ANSI 或单色半块字符绘制吉祥物。
- **等待重启的系统更新：** 已暂存的 macOS 更新、标记了 `RebootRequired` 的 Windows Update 以及等待重启的 Linux `fwupd` 固件在 GUI、TUI 和 CLI 中都会明确显示**等待重启**，不可勾选并防止重复安装。

## chipacabra v0.21.0

并发清理和卸载，不再阻塞不相关的更新。

### 主要更新

- 更新、卸载和清理期间仍可使用标签页、选择、筛选器和 Inspector。
- 更新批次运行时可以删除不相关的应用和残留项。
- 服务器端资源声明保护队列中的每个更新、重叠路径、共享包管理器和独占操作，并返回明确的冲突错误。

### 重要

- 涉及同一应用、同一路径、同一包管理器/缓存或全局系统状态的操作仍会等待当前操作完成。
- 破坏性操作会在后端再次校验，避免过期的界面状态绕过保护。

## chipacabra v0.20.1

修复 macOS 系统更新、Ruby gem 和 Homebrew 失败检测的补丁版本。

### 修复

- macOS 系统更新现在显示已安装的 macOS 或 Safari 版本，并接受包含不换行空格的 `softwareupdate` 标签，因此可以从 chipacabra 安装 macOS 更新。
- Ruby 默认 gem 现在可正确解析，`bundler` 达到所提供版本后不再被报告为失败。
- Homebrew 升级失败现在包含 stdout 诊断，链接错误会显示冲突文件。

## chipacabra v0.20.0

系统更新分区、启动时自更新以及更新的依赖。

### 亮点

- **System 分区：** TUI 和桌面 GUI 中新增独立的顶级 **System** 标签，列出操作系统更新：Windows Update（系统更新和驱动）、macOS `softwareupdate`、Linux 发行版软件包与固件（`fwupd`）以及 Flatpak 运行时。系统更新可以安装，但不能跳过或卸载。
- **自更新：** TUI 在启动时检查 `cpc` 更新，并提供带进度的自更新弹窗（`U` 或设置）。桌面应用在启动时检查更新，显示带下载进度的横幅，可在设置中更新已安装的 `cpc` CLI，并在 Linux 上通过已签名发布清单自更新。
- **Linux 自更新：** `cpc self-update` 现在支持 Linux；已签名清单包含 Linux CLI 和桌面应用资源。
- **依赖：** 两个 workspace 的 Rust 依赖以及桌面 GUI 的 npm 包已更新到最新版本。

### 重要

- 部分操作系统更新安装后需要重启；chipacabra 从不自动重启机器。
- Windows Update 和 `softwareupdate` 安装可能需要数分钟且没有分步进度。

## chipacabra v0.19.1

包含 CI 和测试修复的补丁版本；用户可见行为未改变。

### 修复

- 修复残留代码中的 Linux clippy 和测试（`leftovers/assess.rs`、`leftovers/orphans.rs`）。
- Windows self-update 归档测试现在使用预期的二进制文件名（`self_update/archive.rs`）。
- macOS arm64 CI 现在在 `macos-15` 上运行。
- 更新 GUI 开发工具，覆盖存在漏洞的 `parse5` 依赖。

### 重要

- 未改变用户可见行为。本版本在 v0.19.0 之后基于通过检查的 `main` 重新构建。

## chipacabra v0.19.0

已签名自更新、发布者连续性、更安全的清理、更新策略和漏洞公告查询。

### 主要更新

- **已签名自更新：** `cpc self-update` 检查经 Minisign 签名的发布清单，验证归档 SHA-256 和 `--version` 冒烟测试后原子替换 CLI。桌面应用可在设置中通过已签名的 Tauri updater 检查并安装更新。
- **发布者连续性：** 下载的安装程序和包会与已安装应用的发布者标识及本地信任账本（`trust.json`）比对；发布者变更或加密证据变弱会被拒绝，除非用 `--allow-publisher-change` / `--allow-weaker-evidence` 手动确认。
- **更安全的清理：** 隔离或注册表导出失败时会保留原项目而不是永久删除；包含文档、数据库或嵌套可执行文件的孤立文件夹标记为 `risky`，绝不会被批量选中；忽略符号链接。
- **更新策略：** 可选的 `[policy]` 支持 `auto_cooldown_days`、`auto_major_upgrades` 和 `security_advisories`；Sparkle appcast 解析支持 critical 更新、最低自动更新版本、发布日期和分阶段发布。
- **OSV 公告：** 启用 `security_advisories = true` 时，过时的生态包会在 OSV.dev 上比较；`cpc show` 报告已修复、仍存在和新引入的公告，自动安装可为纯安全修复绕过冷却期。
- **来源学习：** `learn` 从内置 `app-update.yml` 读取 `provider: github` 提示，验证仓库并要求当前平台有兼容的发布资源。
- **更快检查：** 独立的 GitHub 规则和 Sparkle 源使用并行获取，并保持确定性的结果顺序。

### 重要

- 桌面应用在 macOS 上仍为 ad-hoc 签名、Windows 上未签名，因此 Gatekeeper 和 SmartScreen 仍可能警告；更新签名独立于操作系统代码签名进行验证。
- OSV 查询为显式选项，启用时会将精确的包名/版本发送到 `osv.dev`。
- 现有配置文件在未设置新的 `[policy]` 选项时保持旧行为。
- CLI 清单签名私钥保存在 GitHub Actions secret 中；丢失后将无法更新已安装的副本。


## chipacabra v0.18.0

Linux 支持版本。

### 亮点

- Linux 主机支持：XDG 桌面条目扫描器、Flatpak 和 Snap 清单、在单独的 **系统软件包**
  分类中显示 `apt`、`dnf`、`pacman` 和 `zypper` 系统包、语言生态以及强制
  SHA-256 校验的 GitHub Releases。
- Linux 来源通过发行版管理器安装 `.deb`/`.rpm`，AppImage、归档、`.sh` 安装程序和
  二进制文件安装到 `~/.local`。chipacabra 从不以 root 运行：特权命令通过 `sudo`
  （终端授权后）或 `pkexec` 执行。
- Linux 残留清理、缓存维护操作、`cpc doctor` 检查、用于 `cpc schedule` 的 systemd
  用户定时器、TUI 的 **系统** 标签页和桌面 GUI。
- GitHub Releases 现在发布 Linux x64 CLI、GUI 归档和 `.deb`，`scripts/install.sh`
  也支持 Linux。

### 重要

- Linux 没有针对下载的 GitHub 资源的平台签名校验，因此需要匹配的 SHA-256；发行版
  软件包依赖其仓库签名。
- macOS 应用只有 ad-hoc 签名，Windows 安装程序未代码签名或公证，因此 Gatekeeper 和
  SmartScreen 可能会警告。安装程序不会自动更新任何内容。
