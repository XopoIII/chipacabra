# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文

## chipacabra v0.4.0

重要版本：日常使用体验、后台检查、可撤销的安全清理以及新的来源。

### 更新与应用

- 来自 GitHub Releases、Sparkle 和 Mac App Store 的**发布说明**通过 `release_notes` 和 `release_url` 提供：GUI 的 **i** 按钮、TUI 的 `n` 键以及 `cpc show <package> [--json]` 会显示说明、日期和链接。
- 通过配置中的 `skip` **跳过版本**：`cpc skip <package>`、`cpc unskip <package>`、GUI 的 **Skip** 和 TUI 的 `i` 键。被跳过的版本在出现其他版本之前不再提供。
- 安装失败后在 Windows 和 macOS 上检测**阻塞进程**；`--close-blockers`、TUI 的 `c` 键和 GUI 的 **Close & retry** 会关闭它们并重试。
- **没有更新来源的应用**显示在 `cpc scan --unmanaged` 以及 GUI 的 **No update source** 区域，并提供 **Find source**。
- **托盘/菜单栏计数器**：图标标题和提示显示更新数量，菜单包含 **Open chipacabra**、**Check for updates (N)** 和 **Quit chipacabra**；关闭窗口会隐藏到托盘。

### 自动化与诊断

- **`cpc doctor [--json]`** 检查来源工具、GitHub 凭据、缓存、最近快照和定时任务；GUI 底部显示指示器。
- **`cpc check --json`** 保存包含更新、残留、错误和未管理应用的快照；退出码为 `0`（无更新）、`10`（有更新）、`1`（来源错误）。
- **历史记录**保存在 `history.json`，可用 `cpc history [--json]` 查看；GUI 启动时加载到 Activity。
- **定时任务**：`cpc schedule enable --at HH:MM [--mode notify|auto]`、`disable`、`status`；使用 macOS LaunchAgent 或 Windows 任务计划程序，以当前用户运行。
- 通过 macOS `osascript` 和 Windows PowerShell toast 的**通知**。
- **`cpc auto --mode notify|auto`** 和 **`cpc upgrade --auto`**：无人值守运行只安装带 `auto = true` 的规则，并执行通常的签名和 SHA 检查。

### 安全与回滚

- **隔离区与撤销**：删除的文件以及被删注册表键的 `.reg` 导出保存在 `<cache>/chipacabra/quarantine/<op-id>/` 并带有 `manifest.json`；`cpc undo [op-id]` 和 GUI 的 **Undo** 可恢复最近（或指定）的清理。7 天或 512 MB 后自动清理。
- **残留说明**：每个残留都有原因、大致大小和风险（`safe`、`review`、`risky`）；`cpc leftovers [--json]` 和 GUI 会显示。
- **孤立数据**：检测指向不存在程序的 LaunchAgents/LaunchDaemons 和 Windows `Run` 项，以及没有对应已安装应用的 macOS `~/Library` bundle id 文件夹（仅 review）。
- macOS 和 Windows 的清理与卸载在可行时使用隔离区。

### 来源

- **Scoop**（Windows）：`scoop status`，通过 `scoop update` 更新。
- **Chocolatey**（Windows）：`choco outdated -r`，通过 `choco upgrade` 更新。
- **Microsoft Store**（Windows）：`winget --source msstore`，无需 UI 自动化。
- **MacPorts**（macOS）：`port -q outdated`，通过 `port upgrade` 以管理员权限更新。
- 合并优先级：`brew`/`winget` -> `scoop`/`chocolatey`/`macports`/`msstore`/`appstore` -> `sparkle` -> `github` -> `wsl` -> `drivers`。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
- 文档提供英语、俄语和中文版本。
- 有可用更新时 `cpc check` 现在返回退出码 `10`；预期返回 `0` 的脚本需要调整。

完整历史见 [CHANGELOG.zh.md](CHANGELOG.zh.md)。
