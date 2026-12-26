# 更新日志

[English](CHANGELOG.md) · [Русский](CHANGELOG.ru.md) · 简体中文

chipacabra 自首个公开版本以来的所有重要变更。发布版本使用 git 标签；最近已发布版本的说明也保存在 [English](RELEASE_NOTES.md)、[Русский](RELEASE_NOTES.ru.md) 和 [简体中文](RELEASE_NOTES.zh.md)。

## v0.22.0 - 2026-12-26

### 功能
- 将通用立方体图标和 `cp` 文本徽章替换为基于统一 `13x12` 像素网格（`chipacabra_core::brand`）的像素风 Chupacabra 吉祥物，并遵循各平台视觉规范（macOS `824/1024` 圆角矩形与 `~15pt` 菜单栏尺寸，Windows/Linux `896/1024`），覆盖 macOS、Windows、Linux、桌面 GUI、TUI、CLI 以及文档网站。
- 在桌面 GUI 和 TUI 的设置中新增**图标颜色**选择（`自动`自适应单色、`薄荷绿`、`珊瑚橙`、`电光蓝`），持久化到 `gui-settings.json`，并实时更新 GUI 侧栏、macOS 程序坞与菜单栏模板图标、Windows/Linux 托盘和窗口图标、TUI 导航栏和 CLI 横幅。
- 在 `cpc tui`、`cpc` 和 `cpc doctor` 中新增 Unicode 半块像素吉祥物横幅，遵循所选图标颜色、终端主题和 `NO_COLOR`。
- 新增跨平台检测已安装/已暂存但等待重启的系统更新：覆盖 macOS（Update 卷中的 `SystemVersion.plist`）、Windows（`IUpdate.RebootRequired`）和 Linux 固件（`fwupd` 的 `needs-reboot` / `needs-activation`）；GUI、TUI 和 CLI 现在会将其标记为**等待重启**、在 Inspector 中说明状态并阻止重复安装。

## v0.21.0 - 2026-12-26

### 功能
- 更新、卸载或清理运行时，导航、选择和 Inspector 查看不再被锁定。
- 新增更新、卸载、残留清理和维护操作的服务器端资源声明：更新批次运行时可以删除不相关的应用和残留，同时保护队列中的更新、重叠路径和共享包管理器。
- 新增按操作取消（`cancel_operation`）、活动操作快照（`active_operations`）以及用于并发操作的独立日志/日志文件。

## v0.20.1 - 2026-12-26

### 修复
- macOS 系统更新检查现在显示已安装的 macOS 和 Safari 版本，并接受包含不换行空格的 `softwareupdate` 标签。
- 修复 gem 版本校验将 Ruby 默认 gem（如 `bundler (default: 4.1.4, 4.1.3)`）误判为过旧的问题。
- Homebrew 升级失败错误现在包含 `stdout` 诊断，链接冲突会列出冲突文件。

## v0.20.0 - 2026-12-26

### 新功能
- 在 TUI 和桌面 GUI 中新增独立的顶级 **System** 分区，用于操作系统更新：`windows-update`（非驱动类 Windows Update 软件更新）、`macos-update`（`softwareupdate`）、Linux `firmware`（`fwupdmgr`）、`flatpak-runtime`，以及现有的 Linux 系统软件包和 Windows Update 驱动。系统更新不能跳过或卸载，且不受配置文件跳过规则影响。
- 新增启动时自动检查更新和交互式自更新流程：TUI 提供自更新弹窗（`U` 或设置）、进度条、启动横幅和侧栏操作；桌面 GUI 提供带下载进度的更新横幅，可在设置中更新已安装的 `cpc` CLI，并在 Linux 上通过已签名发布清单自更新。
- 签名 CLI 清单新增 Linux `cpc` 资源以及桌面应用 `guiAssets`。
- 更新了两个 workspace 的 Rust 依赖以及桌面 GUI 的 npm 包。

## v0.19.1 - 2026-12-24

### 修复
- 修复残留代码中的 Linux clippy 和测试（`leftovers/assess.rs`、`leftovers/orphans.rs`）。
- Windows self-update 归档测试改用预期的二进制文件名（`self_update/archive.rs`）。
- macOS arm64 CI 的 runner 切换为 `macos-15`。
- 更新 GUI 开发工具，覆盖存在漏洞的 `parse5` 依赖。
- 未改变用户可见行为；本次发布基于通过检查的 `main` 重新构建。

## v0.19.0 - 2026-12-24

### 功能
- 新增 `cpc self-update`：使用经 Minisign 签名的发布清单（`chipacabra-release.json`），验证 SHA-256/大小，解压归档并原子替换二进制文件；拒绝开发构建。
- 设置中新增通过已签名 Tauri updater 检查并安装桌面应用更新。
- 新增发布者身份固定（macOS Team ID、Windows 证书主题）与本地信任账本；发布者变更和证据变弱需要显式手动标志。
- 新增可选 `[policy]` 设置：发布冷却、手动 major 升级、OSV 公告查询，以及 Sparkle critical/phased/minimum-auto 提示。
- `learn` 可从自带 `app-update.yml` 读取提示（`provider: github`，验证 owner/repo）。
- 显式启用后使用 OSV 公告比较丰富生态包更新；`cpc show` 和 JSON 显示已修复/仍存在/新引入的公告。
- 独立 GitHub 规则和 Sparkle 源并行加载，同时保持确定性输出顺序。

### 修复与清理安全
- 隔离或注册表导出失败时保留残留项目，而不是永久删除。
- 包含文档、数据库或嵌套可执行文件的孤立应用数据文件夹标记为 `risky`，忽略符号链接，并在清理前重新评估风险。
- 所有 GitHub Actions 固定到 commit SHA，添加检查脚本，并把可变的 actionlint 下载替换为固定校验解压。

## v0.18.0 - 2026-12-23

### Linux 支持

- 新增 Linux 主机后端：XDG 桌面条目扫描器、Flatpak 和 Snap 清单，以及用于
  `apt`、`dnf`、`pacman` 和 `zypper` 软件的 `linux` 来源，并单独显示在
  **系统软件包** 分类中。
- 在 Linux 主机上启用语言生态和 GitHub Releases：自动选择 Linux 资源，强制要求
  SHA-256 校验，`.deb`/`.rpm` 通过发行版管理器安装，AppImage、归档、`.sh` 和
  二进制文件安装到 `~/.local`。
- 新增 Flatpak 和 Snap 来源，以及通过所属包管理器、Flatpak/Snap 命令或用户级桌面
  条目清理来卸载 Linux 应用。
- 新增 Linux 残留清理、缓存维护操作、`cpc doctor` 检查和用于 `cpc schedule`
  的 systemd 用户定时器。
- chipacabra 在 Linux 上从不以 root 运行：特权命令逐条通过 `sudo`（交互式
  `sudo -v` 授权后）或 `pkexec` 提权。
- 新增 TUI 的 **系统** 标签页和通过 `pkexec` 的 Linux 桌面 GUI 支持；CI 在
  Linux 上构建 GUI，发布版本包含 Linux x64 CLI、GUI 归档和 `.deb`；`install.sh`
  现在也支持 Linux。

## v0.17.3 - 2026-12-23

- GUI 现在可以逐条规则解决配置同步冲突，WSL 更新操作已右对齐。
### 修复与更安全的清理

- 桌面 GUI 和 TUI 中的应用与更新搜索现在只匹配应用名称和包 ID；来源、版本、发布者及其他元数据不再参与文本搜索。按来源筛选仍由单独的来源过滤器负责。
- 清理操作完成后按钮会立即恢复可用；清理计划只在后台为受影响的来源重新计算，操作后的更新检查不再阻塞界面。
- 维护操作可展开完整的路径详情并显示每条路径的大小；基于路径的操作会为每条路径提供独立的确认清理按钮，后端会验证所选路径确实属于该操作。
- macOS 系统诊断日志现在使用管理员权限运行 `/usr/bin/log erase --all` 而不是 `rm -rf`；已移除受保护的 CoreSimulator dyld 缓存清理项，并去除管理员命令错误中的 `osascript` 包装。

## v0.17.2 - 2026-12-23

### 文档与 TUI

- 替换过时截图，新增英文、俄文和简体中文本地化高 DPI 截图（`docs/screenshots/{en,ru,zh}/`），覆盖桌面 GUI（One Dark / One Light 更新页、WSL2、清理、应用）和交互式 `cpc tui`（One Dark / One Light 更新页、清理、应用）。
- 新增可复现的截图生成脚本（`scripts/gen-screenshots.mjs`），渲染真实 SolidJS GUI 与真实 `ratatui` 帧，并使用原生 `.app` 图标。
- 重写三种语言的 README 截图展示区：带主题自适应切换的 GUI 与 TUI 主视觉，以及可折叠图库。
- TUI 左侧导航栏从 22 列加宽到 24 列，避免宽布局下清理大小徽章（`610.0 MiB`）被截断。

## v0.17.1 - 2026-12-23

### TUI

- 修正 `u` / `x` 的职责：`u` 只执行更新、清理或维护，绝不卸载；`x` 在 Updates 和 Apps 中卸载选中（或当前）应用，并已显示在 Updates 操作栏中。卸载过程新增独立进度界面，卸载失败会显示在日志和提示条中。
- 鼠标输入更可靠：显示捕获错误、每帧处理所有待处理终端事件、窄顶栏中的 Doctor/Settings 可点击、点击区域考虑宽 Unicode 字符、弹窗列表支持滚轮滚动、点击非破坏性弹窗外部可关闭弹窗，并修复低矮终端中的弹窗滚动。
- `n` 在 Apps、Cleanup 和 Activity 中打开详情；Apps 操作提示与当前行类型一致。帮助已提供英文、俄文和中文版本，Windows 系统语言现在通过操作系统区域设置检测。
- 修复筛选与选择：`a` 会选择 WSL 更新，隐藏项不会保持选中，筛选覆盖显示字段（已安装版本、发布者、路径、本地化标签、残留风险/大小），应用类型标签已本地化，过期或不兼容的来源筛选会重置，计数保持一致。
- 更新英文、俄文和中文 CLI/TUI 文档。

## v0.17.0 - 2026-12-23

### TUI

- `cpc tui` 全面重构：采用与桌面 GUI 一致的自适应三栏组件布局——左侧导航栏（实时计数与 Doctor 状态）、中间工具栏（搜索/来源过滤/分组）、工作区与操作栏，以及右侧实时检查器（按 `I` 切换，`J`/`K` 或鼠标滚轮滚动）。布局可自适应至 80x24 终端。
- 主题系统：默认 `Terminal (ANSI)`，另提供 `One Dark` 与 `One Light` truecolor 主题；界面本地化（`System`、`English`、`Русский`、`简体中文`）；默认启用鼠标点击与滚轮支持并可在设置中关闭。主题、语言和鼠标偏好保存在 `gui-settings.json`。
- Updates 与 Apps 功能对齐：来源过滤（`p`）、平铺 / 按来源分组（`g`）与可折叠分组、可折叠的 WSL2 与 Skipped 区域（Windows 上后台扫描 WSL2）、Apps 分段子标签（`All`、`Up to date`、`WSL2`、`No source`）。
- 交互式卸载预览弹窗（单项与批量，macOS 可选择残留项）、非阻塞的来源查找（含 GitHub 发布预览与资产选择），以及阻塞进程、更新/来源/同步错误和中断批处理的上下文提示条。
- 统一的 Cleanup 分区（残留项按类型和大小排序并显示可释放总量，异步加载缓存维护）、隔离区撤销选择器（`z`）、会话日志窗口（`L`）、Doctor 弹窗（`d`）与自动修复报告、OSC 52 复制 CLI 命令（`y`）、打开发布链接（`o`）和显示路径（`e`）。
- 设置弹窗（`s`）：主题、语言、鼠标、GitHub 认证（Device Flow / PAT 与 API 配额）、Gist 配置同步（启用、关联、立即同步、断开、删除）以及每日计划任务。
- 新增 TUI 状态、i18n、格式化和宽/窄布局渲染测试；更新英文、俄文和中文的 CLI/TUI 文档。

## v0.16.2 - 2026-12-22

### 共享应用层

- 新增 `chipacabra-app`：CLI、TUI 和 GUI 共享的用例层，涵盖检查、批量安装、skip/learn、清理、维护、卸载规划与执行、诊断、GitHub 认证、Gist 同步和计划任务。进度和逐项结果通过类型化 `AppEvent` 传递；取消使用带作用域的 `CancelToken`，同时保留旧的进程级标志作为后备。
- GUI 的清理、维护、doctor 修复、GitHub 认证、Gist 同步、来源搜索和单项卸载现在委托给共享服务；托盘、Touch ID、提权和 App Store 批量安装等平台助手仍留在 GUI 适配器中。

### CLI

- 新命令：`cpc clean`（别名 `cleanup`）、`cpc maintenance`、`cpc uninstall`、`cpc quarantine` 和 `cpc doctor --fix`；`cpc apps` 是 `cpc scan` 的别名。破坏性命令先显示计划，支持 `--dry-run`、`--yes` 和 `--json`，非 TTY 环境需要 `--yes`，数据输出到 stdout，进度和错误输出到 stderr。
- `cpc check`、`show`、`skip`、`unskip`、`upgrade`、`auto`、leftovers、undo、doctor、history、schedule、sync 和 auth 均通过共享应用服务执行。

### TUI

- `cpc tui` 现在包含六个分区（Updates、Apps、Cleanup、Maintenance、Activity、Doctor），支持数字/Tab 切换、确认弹窗、取消运行中的操作、详情窗口和分区帮助。
- Updates 显示安装阶段、跳过行及 skip/unskip、阻塞进程重试和提供程序错误。Apps 显示最新、WSL 和无来源应用，支持卸载和来源选择（GitHub、包管理器、可选资产）。Cleanup 按风险/大小/原因清理残留并撤销隔离；Maintenance 运行来源缓存清理；Activity 和 Doctor 显示历史、检查和安全的自动修复。
- 新增无头渲染、状态、取消和来源选择器测试。

### 测试与文档

- 新增 `chipacabra-app` 单元测试、CLI 集成测试和 TUI 测试；更新英文、俄文和中文的 CLI、TUI 与开发文档。

## v0.16.1 - 2026-12-22

### 发布与安装

- GitHub Releases 现在包含桌面 GUI：适用于 macOS Apple Silicon 和 Intel 的 `chipacabra.app` 归档（ad-hoc 签名），以及 Windows x64 的当前用户 NSIS 安装程序。发布 workflow 会根据标签校验所有项目版本，检查 macOS 包元数据，对 macOS 应用进行 ad-hoc 签名，并为 CLI 和 GUI 资源生成 `SHA256SUMS` 与来源证明。
- `install.sh` 和 `install.ps1` 现在会同时安装桌面应用和 `cpc`，在修改系统前用 `SHA256SUMS` 校验两个归档，并在安装后询问要启动桌面应用、`cpc tui` 还是什么都不启动。`CHIPACABRA_LAUNCH=gui|tui|none` 或 `CHIPACABRA_NO_LAUNCH=1` 控制该询问，`CHIPACABRA_APP_DIR` 可更改 macOS 应用目录。
- 英文、俄文和中文的 README、FAQ、GUI 与开发指南说明了桌面下载、安装位置和未签名二进制文件的警告。

## v0.16.0 - 2026-12-22

### 发布与安装

- GitHub Releases 现在通过 `.github/workflows/release.yml` 发布适用于 Windows x64、macOS Apple Silicon 和 macOS Intel 的预编译 `cpc` 归档，并附上 `SHA256SUMS` 与 GitHub 构建来源证明。该 workflow 会校验标签与 workspace 版本是否一致，并对原生二进制做冒烟测试。
- 一键安装脚本 `install.sh`（macOS）和 `install.ps1`（Windows）会下载最新发布，用 `SHA256SUMS` 校验归档，把 `cpc` 安装到用户目录并打印后续步骤。`CHIPACABRA_VERSION` 可固定版本，`CHIPACABRA_INSTALL_DIR` 可更改安装目录。
- README、FAQ 和开发指南已用英语、俄语和中文说明下载、校验和与 attestation 验证以及发布流程。

## v0.15.0 - 2026-12-22

### 提供程序与 Windows 清单

- 显式 `msstore` 配置规则现在从公开的 Microsoft Store 显示目录解析最新的兼容包版本，支持 ETag 缓存并在失败时回退到 `winget show`。更新通过 `winget install --source msstore` 安装，因为 `winget upgrade` 看不到 Store 目录版本。
- 自更新或由系统/厂商管理的 Windows 组件（Steam 内容、Office Click-to-Run、Visual Studio Installer/SDK 组件、Windows Update 组件、NVIDIA/Intel/Realtek 驱动和 HP 打印机软件）被归类为已管理（`steam`、`office`、`visual-studio`、`windows-update`、`nvidia`、`intel`、`realtek`、`hp`），显示在 **已是最新** 而不是 **无来源**。
- 没有自动来源的厂商应用（CryptoPro、Rostelecom/Госуслуги 插件）仍留在 **无来源**，并给出具体说明。

## v0.14.0 - 2026-12-22

### 桌面 GUI

- 清理范围新增 Windows 存储：浏览器配置文件缓存（Chrome、Edge、Brave、Chromium、Yandex 和 Firefox）、Zed、VS Code 和 TabNine 缓存、崩溃转储和 VS Code 日志、`%LOCALAPPDATA%\npm-cache` 中的 npm 缓存、GUI WebView 缓存，以及通过一次管理员授权清理 Windows Update、传递优化和错误报告等系统缓存。
- WSL2 清理新增 nvm 下载缓存、uv 缓存、pnpm 存储和 goimports 缓存操作。
- 应用标签页新增分段筛选 **All / Up to date / WSL2 / No source**；**WSL2** 和 **No source** 改为停靠在操作栏上方的可折叠手风琴，标题始终可见，内部行宽与主机应用一致。工具栏来源筛选器也列出 **WSL2** 和 **No source**。
- 清理操作的内联确认将取消叉号放在确认按钮左侧的预留位置，使按钮的位置和尺寸保持不变。

### 提供程序与可靠性

- nvm 更新（宿主机和 WSL2）在安装新版本并迁移全局包后会移除被替换的 Node 版本，修复 Node.js 更新反复出现的问题。
- WSL2 中通过 nvm 卸载 Node 版本时，会先切换到其他已安装版本（如果它是唯一版本则停用 nvm）并更新默认别名，然后再卸载。
- WSL2 中 pip 更新遇到 Debian 管理的依赖导致 `RECORD file not found` 时，会使用 `--ignore-installed` 重试。
- Go 工具（宿主机和 WSL2）使用 `go version -m` 记录的包路径进行安装，修复 `staticcheck` 等嵌套命令的 `go install` 失败。
- WSL2 npm 卸载预览和日志会标明目标 nvm Node 版本。

## v0.13.0 - 2026-12-22

### 桌面 GUI

- 应用标签页新增 **WSL2** 区域：按发行版分组列出 APT、DNF、Pacman、Zypper 以及全局 npm、nvm、Cargo、pip、pipx、gem 和 Go 环境的已安装包，显示包管理器、已安装版本和可用更新，并支持通过现有预览批量卸载。
- WSL2 更新现在向底栏报告下载和安装阶段、已下载字节、已知总大小以及根据发行版缓存采样的传输速度。
- 清理标签页新增 WSL2 操作：APT/DNF/Pacman/Zypper 缓存和 autoremove、npm 缓存/npx/日志、pip 缓存、Cargo 注册表和 git 缓存、`gem cleanup`/gem 缓存及 Go 缓存。
- 选择大量应用进行批量卸载时，卸载列表不再折叠成空白条；模态卡片保持高度并可滚动。
- WSL2 发行版标题和操作按钮会换行显示，不再溢出。
- 用户范围的更新和按用户安装的工具现在在提权的 Windows 辅助进程之外运行，而机器范围的 winget 和 GitHub 安装仍共用一个 UAC 提示。

### 提供程序与可靠性

- WSL2 pip 检查会跳过 `/usr/lib` 下由 Debian/Ubuntu 管理的分发包，避免 `RECORD file not found` 失败；WSL2 npm 更新安装检查提供的兼容版本而非 `@latest`，修复旧 Node 版本上的 `EBADENGINE`。
- 主机 npm 更新同样固定为提供的版本；pip 检查优先使用 `python -m pip`，并在启动器拒绝运行时回退到下一个候选。
- 控制台输出解码现在识别带 BOM 和不带 BOM 的 UTF-16LE/UTF-16BE，修复诊断中乱码的 `wsl.exe --status` 输出。
- winget 对用户范围包报告明确的管理员上下文错误；当安装多个版本且提示无可用升级时重试，并在全新安装前移除所有已安装版本。
- Windows 注册表扫描将 Qt maintenance tool 图标路径解析为实际产品可执行文件，并在可执行文件报告较新版本时采用该版本。
- 存在过期重复项时，Roblox 保留最新的已安装条目。

## v0.12.0 - 2026-12-22

### 桌面 GUI

- 来源清理现在也覆盖包管理器之外的存储：在 `~/Programming`、`~/Projects`、`~/Developer`、`~/src` 和 `~/code` 下通过 `CACHEDIR.TAG` 发现的 Cargo `target/` 构建目录（可用 `CHIPACABRA_PROJECT_ROOTS` 覆盖）、Chrome/Brave/Edge 缓存和浏览器更新下载、Zed 与 TabNine 缓存、超过 7 天的临时文件和用户日志，以及 chipacabra 的 WebView 缓存。macOS 还提供 CoreSimulator dyld 缓存和系统诊断日志清理，只需一次管理员授权。
- 按文件年龄过滤的清理操作在预览时只统计真正会被删除的文件。即使没有活动的更新来源，清理标签页也会保留来源清理区域，并把残留项体积标为可清理而不是可释放。
- Cargo 注册表缓存操作还会清理稀疏注册表索引。
- 隔离区在 CLI 和 GUI 启动时自动按 7 天 / 512 MB 清理，残留项清理说明会提示文件在清理或 `cpc undo` 前仍保留在隔离区。
- macOS 孤立数据检测不再把已安装应用的 helper/companion bundle（Telegram、Bitwarden、Keka 等）或 chipacabra 自身数据当作残留项。

### CLI

- 新增 `cpc storage [--path <dir>] [--limit N] [--files <MB>] [--json]`，显示指定路径下最大的目录以及可选的大文件。

### 文档

- 以英文、俄文和中文记录了存储清理、隔离区自动清理和 `cpc storage`。

## v0.11.0 - 2026-12-22

### 桌面 GUI

- 清理标签页为每个活动来源添加清理操作：Homebrew 旧版本、未使用依赖和缓存；npm 缓存、旧 npx 包和日志；pip 缓存；Cargo 注册表和 git 缓存；`gem cleanup`、RubyGems 缓存和损坏的 gem 安装；App Store 缓存和下载；GitHub 发布缓存；以及旧的 chipacabra 操作日志。每个操作都显示预览、大小、确认和结果。
- 清理在底栏显示实时进度（当前项目或命令行、计数，以及总量未知时的动画进度条），并可停止。删除所有残留项改为可取消的后端批量操作，带进度和部分结果。
- 过长的命令输出从尾部截取摘要；Homebrew 部分清理失败时显示简短警告，不再输出整个 `Removing:` 日志。
- 残留项移到来源清理上方，支持删除全部和按组删除，并在加载清理选项时显示加载占位块。
- 窄窗口下底栏进度条移动到文字下方，不再遮挡下载速度。
- Touch ID 设置会说明 macOS 何时需要“完全磁盘访问权限”，并提供打开隐私设置的按钮；清理 `osascript` 错误包装。
- App Store 单项更新和 Homebrew 升级现在转发提供程序进度，包括通过缓存采样估算 Homebrew 下载速度。

### 提供程序与可靠性

- 版本比较正确处理混合字母数字预发布版本（`10.1beta04` > `10.0.3`），不再向 beta 应用推荐旧稳定版降级。
- Sparkle 按构建版本（`sparkle:version`）选择 appcast 项并检查已安装 bundle 的构建号，修复因异常 `shortVersionString`（如 Ghostty 旧提交哈希条目）导致的误报更新。
- Cargo 更新保留原始安装的 features（`--features cli`），重型构建最长等待 60 分钟，并在完成后验证已安装版本。
- `gem` 优先使用 Homebrew Ruby，对受保护目录回退到 `--user-install` 或在 macOS 请求管理员权限，检测返回码为 0 的 `RubyGems` 错误，验证安装版本并过滤损坏扩展警告。
- pip 自升级对 Homebrew 管理的 pip 使用 `--ignore-installed` 回退，删除过期分发元数据并验证最终版本。

## v0.10.0 - 2026-12-21

### 桌面 GUI

- 添加实时安装进度：下载显示已传输大小、总大小和速度，winget 阶段（准备、下载、校验、安装）、重试提示以及底栏中的安装计时器。
- 成功更新的项目在结果到达后立即从更新列表移除；失败项目保留并显示简短的首行错误，完整详情位于活动记录和日志提示中。
- 在禁用的“更新”按钮上悬停时显示“停止”按钮。它会终止当前进程树并停止剩余项目，已完成的更新保持生效。
- 支持从更新标签页、应用标签页和 WSL2 发行版批量卸载，提供统一预览、进度、逐项结果和失败重试。宿主机卸载共享一次 UAC 提示。
- 提权安装 helper 现在自行维护操作日志、历史记录、active-operation journal 和心跳。关闭 GUI 不会中断批次，重启后会重新连接实时进度或记录中断标记。
- 为 GitHub 设备代码添加复制按钮，并列出 GitHub 上的配置 Gist，方便选择并关联另一台机器的 Gist。
- 活动记录最多保留 200 条；历史详情包含更新前后版本和耗时。

### 提供程序与可靠性

- winget 临时网络错误最多重试三次并提供分类错误消息。安装技术变化（PowerShell MSI → MSIX）时先卸载旧版本，失效包尝试直接安装，并在一次重试前关闭阻塞应用。
- pip 拒绝修改自身时通过 `python -m pip` 重试自升级；pip 更新和卸载会传入 `--break-system-packages`，旧版 pip 自动回退。
- 为 GitHub Releases、Roblox、Sparkle、macOS 安装器和 WSL 添加带进度的流式下载。Windows 控制台输出先按 UTF-8 解码，失败后回退 CP866。
- WSL npm 预览不再把 Node 版本文本追加到 shell 命令中。

## v0.9.2 - 2026-12-21

### 桌面 GUI

- 为 GUI 添加英语、俄语和简体中文本地化。默认跟随系统语言（不支持时回退英语），设置中提供 System / English / Русский / 简体中文 选择，可立即切换并持久保存。进度、诊断、历史、清理和来源错误改为带键消息，工具和系统的原始输出保持不变。
- 为 macOS 管理员授权添加 Touch ID 支持。可在设置中于 `/etc/pam.d/sudo_local` 启用 `pam_tid.so`；特权操作通过 `sudo` 使用 Touch ID 认证，并可回退到密码输入。
- 选中的 Mac App Store 更新现在以一次特权批处理执行，只请求一次密码/Touch ID，同时保留每个应用的进度、结果和日志。
- 失败的更新保留在列表中，显示包含具体错误的汇总横幅，并提供重试失败项与打开 Activity 的按钮；来源错误横幅新增“重新检查”。
- Inspector 启动时显示概览，切换标签时不再自动选择第一行。
- 清理属于 root 的 launchd 自启动残留时会请求管理员权限；下载失败和应用扩展产生的误报阻塞提示已移除。

### 来源与可靠性

- Mac App Store 包捕获现在会在下载开始时立即硬链接最新的 `.pkg`，跟踪 inode/大小/mtime，校验归档，快速轮询短暂存在的 `receipt`，必要时回退到已安装的 MAS receipt。
- Sparkle 下载不再受 10 MiB 限制；根据 appcast 长度允许最大 512 MiB 的归档，修复 Keka 等大型更新。
- 在 `docs/gui.md` 和 `docs/development.md`（含俄语与中文镜像）中记录本地化、Touch ID 和 App Store 行为。

## v0.9.1 - 2026-12-21

### 文档与 GUI 细节

- 使用新版三栏 GUI 的高分辨率截图替换旧截图（`overview-dark`、`overview-light`、`wsl2`、`cleanup`、`apps`）。
- 精简并更新 `README.md`、`README.ru.md` 和 `README.zh.md`，加入自适应浅色/深色主题的主图、可折叠截图画廊以及指向 `docs/` 与文档站的简洁目录表。
- 更新 `scripts/build-docs-site.mjs`，在构建文档站时正确重写 HTML `<img src>` / `<source srcset>` 以及嵌套徽章链接。
- 更新 GUI 侧边栏中的版本标识以匹配当前版本。

## v0.9.0 - 2026-12-21

### 桌面 GUI 重构

- 桌面窗口改为三栏布局：左侧导航栏包含各分区实时计数、WSL2 状态、Undo cleanup、Doctor 和 Settings；中间工作区包含统一工具栏（实时搜索、来源过滤、平铺/按来源分组、刷新）和底部操作栏；右侧 Inspector 在宽度小于 840 px 时变为滑出抽屉。默认窗口为 960×660（最小 600×520），支持 System / Dark / Light 主题。
- SolidJS 前端拆分为多个模块（`Sidebar`、`Toolbar`、`UpdatesView`、`AppsView`、`CleanupView`、`ActivityView`、`Inspector`、`Dialogs`）。Inspector 显示发布者、来源与包 ID（可复制）、发现来源、bundle ID、安装路径及在文件管理器中显示、原始版本、可复制的 `cpc` 命令以及带发布页面链接的 release notes。
- **Up to date** 与 **No update source** 合并到 **Apps** 标签页，并提供分段过滤；卸载预览现在也支持已是最新和已跳过的应用，而不仅是待更新应用。新增 Settings（Appearance/GitHub/Gist sync）、带 **Fix all** 的 Environment diagnostics、快捷键（`/`/`⌘K`、`1`–`4`、`⌘R`、`Esc`）以及更安全的 `open_url`/`reveal_path` 命令。
- **Cleanup** 残留项按类别分组，显示可回收空间、风险标签并支持行内删除；修复了长列表被裁剪而无法滚动的问题。
- WSL2 后台结果合并现在覆盖 skipped、up-to-date、leftover 和 unmanaged 条目，并在详细对话框中显示进度错误。

### 来源与提供程序

- 新增 Windows 版 **Roblox** 提供程序（Player 和 Studio）：从 `Roblox*Beta.exe` 读取已安装产品版本，查询 Roblox LIVE client-version API，提供 `setup.rbxcdn.com` 上对应版本的安装程序，并在运行前验证 Authenticode。`winget` 现在跳过 Roblox 引导程序包，注册表扫描会读取真实产品二进制的元数据。
- macOS 新增 Ghostty 的自动 Sparkle 检测：当 `com.mitchellh.ghostty` 具有 `SUPublicEDKey` 但没有 `SUFeedURL` 时，扫描器使用官方稳定 appcast `https://release.files.ghostty.org/appcast.xml`。appcast 解析器现在也支持 `sparkle:fullReleaseNotesLink`。
- GitHub 仓库预览现在将缺失的 `/releases/latest`（HTTP 404）视为没有已发布版本，并显示可操作的警告，而不再报告提供程序 HTTP 404 错误。

### 修复与维护

- 修复 macOS 上 operations checks 的构建，并更新提供程序覆盖与测试。
- 更新英文、俄文和中文文档、README 与 `llms.txt`。

## v0.8.1 - 2026-12-21

### WSL2 与 GUI

- WSL2 检查现在在主机应用列表加载完成后于后台运行，窗口可立即使用，无需等待 WSL2 包。刷新时会丢弃过期的后台结果。
- 页脚显示旋转的 WSL2 进度指示器（即使 Windows 关闭动画也会旋转），包含当前阶段和百分比；点击可打开详细进度窗口，查看阶段记录和错误。
- 成功更新的主机应用会立即移入 **Up to date**，并显示新版本、显示名称和来源，而不是等到下次刷新前消失。

### Windows 更新与卸载

- 修复了 Windows 提权卸载在卸载程序写入错误信息但退出码为 0 时误报失败的问题；注册表清理将已删除的键视为成功，路径清理会短暂重试以适配异步 NSIS 卸载程序。
- 提权的 PowerShell 辅助脚本改为隐藏启动，卸载和包管理器更新时不再闪现控制台窗口。
- Chocolatey 的 MSI 更新（包括 `nodejs`/`nodejs.install`）会传递 Restart Manager 属性，避免 Windows Installer 因等待重启无法重启的进程而卡住近一分钟。页脚在安装或卸载期间也会显示旋转指示器。

## v0.8.0 - 2026-12-21

### 语言生态

- 在 Windows 和 macOS 上新增 `npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem` 和 `go`
  来源；它们的包会进入扫描清单和 **Up to date**，支持带命令预览的更新与卸载，且不会被视为无来源应用。
- 在 WSL2 发行版内加入相同的生态：系统 npm 和每个 nvm Node 版本的全局 npm 包、nvm Node
  版本、`cargo install` 程序、全局 pip 包、pipx 环境、gem 以及 Go 工具。项目仓库、虚拟环境和项目
  `node_modules` 永远不会被检查或更新。
- WSL 生态检查从 `$HOME` 运行，忽略 `/mnt` 和项目内 `node_modules`，清除项目环境覆盖，并且 pip
  只使用全局基础 Python 解释器。
- 更新键和 GUI 行包含生态变体（例如 nvm Node 版本），以便分别更新不同环境；WSL 行会显示其管理器和变体。

### GitHub Releases 与 WSL 规则

- GitHub 配置文件规则可以通过 `distro = "<名称>"` 指向 WSL 发行版。未指定资源模式时优先选择
  Linux 软件包和归档；在以 root 身份安装到发行版内之前，必须匹配规则中的 `sha256` 或 GitHub 资源摘要。
- 规则同步和 skip/upsert 身份包含 `distro`，使主机规则与 WSL 规则保持独立。

### 卸载与 GUI

- 修复了 Windows 提权卸载在卸载程序向 stderr 写入内容但退出码为 0 时误报失败的问题；路径清理会短暂重试，
  避免异步 NSIS 卸载程序产生虚假的“文件正在使用”警告。
- WSL 生态行显示管理器和变体标签，按行锁定 `pacman`，并支持生态包的卸载预览。
- 更新了英文、俄文和中文文档、README、配置示例和 `llms.txt`。

## v0.7.0 - 2026-12-21

### 来源与无来源应用

- **No update source** 现在在所有提供程序运行后计算，并排除已出现在更新、已跳过或已是最新列表中的应用；可识别 `PowerShell` / `PowerShell 7.6.x` 之类的规范化重名，忽略无来源 ARP 条目，并过滤内置 Microsoft AppX 组件。
- 修复 `winget` 表格在宽列坍缩为单个空格时的解析（恢复 Google Chrome 等行），并修复带 Available 列的 `winget list` 解析。
- `winget` 和 `msstore` 显式配置规则现在通过 `winget show` 检查包，并可管理未出现在 `winget upgrade` 表格中的应用。
- **Find source** 同时搜索 GitHub、winget 和 Microsoft Store 包，显示来源与版本候选，保存所选规则并立即检查应用；即使 GitHub 搜索失败，包候选仍然可用。
- 无来源的驱动和系统组件行会说明更新方式：Windows Update、OEM/Intel/NVIDIA 工具、Microsoft Store、Steam、Office Click-to-Run 或 Edge 更新器。

### Desktop GUI 与 Windows

- **No update source** 现在与 WSL、Up to date、Skipped、Leftovers 和 Activity 一样可折叠。
- 底部诊断、刷新和设置按钮统一为 32x32、相同图标、悬停样式和 8px 间距；底部内边距保持对称。
- 修复 Windows 构建/开发问题：`providers::macports` 在所有平台可用且 macOS 辅助函数按 cfg 限制，`lucide-solid` 在 Windows 上为 Vite/Solid 输出 file URL，残留自启动扫描使用 `map_or_else`。

## v0.6.0 - 2026-12-20

### 更新来源与扫描

- Scoop 包从 `~/scoop` 和全局清单发现，Chocolatey 包从 `lib` 目录的 `.nuspec` 发现，MacPorts 端口通过 `port installed` 发现；它们会加入受管理清单并在 GUI 中显示来源。
- Scoop、Chocolatey 和 MacPorts 的更新可通过各自的包管理器卸载。Chocolatey 的升级和卸载通过一次 UAC 提权执行；MacPorts 使用管理员授权提示。
- Windows 新增孤立数据复核扫描（`%APPDATA%`/`%LOCALAPPDATA%`）以及检查计划任务是否指向缺失的可执行文件；新增 `cpc orphans [--json]` 命令。
- Windows 阻塞进程检测改用 Restart Manager API。

### GitHub 来源、认证与同步

- `learn --asset` 和 GUI 新增的安装包下拉框会把显式选择保存到当前 `os-arch` 的 `assets` 中；自动选择不会固定安装包。
- TUI 在 GitHub 搜索结果不明确或为空时提供候选选择器和手动 URL/`owner/repo` 输入；匹配逻辑跟踪 `updated_at` 并增加描述/平台加分；仓库搜索使用 ETag 缓存。
- Gist 同步在并发修改时重试，CLI 和 TUI 在 `skip`/`unskip` 后推送，显示 Gist 链接和上次同步摘要，逐行列出冲突，本地设置使用 `0600` 权限，并新增带确认的 **Delete Gist** 操作。
- `doctor` 检查 Windows Update 驱动来源并显示最近的来源错误；令牌检查显示 API 重置时间；Tauri 登录命令改用文档中的名称。

### GUI、TUI 与文档

- Leftovers 标题显示将释放的总空间；设置中说明 classic 和 fine-grained 令牌的 scope；TUI 底栏报告配置同步错误。
- 更新了英文、俄文和中文文档，包括贡献者 OAuth App 注册说明。

## v0.5.1 - 2026-12-20

### 修复

- 版本比较支持分别报告短版本和数字 build 的 macOS 应用（`5.1.1` + `10` 对应发布标签 `5.1.1.10`），不再为 AmneziaVPN 错误提示更新。
- 添加 GitHub 来源时只检查新规则，不重新扫描所有提供程序和应用；结果直接更新列表、unmanaged 应用和托盘计数。
- 没有更新的受管理应用显示在 **Up to date** 区域及来源，添加来源后应用不再从窗口中消失。
- 跳过的更新列在 **Skipped** 区域并可逐个恢复；**Skip** 和 **Restore** 显示内联加载状态并阻止重复点击。
- 清理后的 leftovers 立即从列表移除，review 说明改为信息提示，已删除条目会被正确清理。

### 桌面 GUI

- 操作按钮高度现在与相邻输入框一致。
- **Activity** 默认折叠，并与 WSL、**Up to date**、**Skipped** 和 **Leftovers** 使用相同的可折叠标题样式。
- 自定义 SVG 和字符图标已替换为支持 tree-shaking 的 `lucide-solid` 按图标导入；小型兼容层为 Solid 2 提供 `splitProps`。

## v0.5.0 - 2026-12-19

### 诊断与来源查找

- 底部的 `doctor` 徽标现在是按钮：打开面板显示所有环境检查、详情和 **Check again**；来源检查错误会逐条列出。
- **No update source** 区域新增 `?` 按钮，解释应用为什么没有可用来源。
- 更智能的 GitHub 搜索：拆分 CamelCase 单词、尝试多组查询、按发布者给仓库所有者评分；`AmneziaVPN` 可以找到 `amnezia-vpn/amnezia-client`。
- **Find source** 打开仓库选择器：显示候选的描述、星标、语言、最后推送时间和 archived/fork 标记，支持手动输入 GitHub 链接或 `owner/repo`，并在保存前预览最新发布版和兼容安装包。
- `cpc learn` 接受 GitHub 链接（含 `.git` 或发布页面路径）；存在歧义时显示更详细的候选。

### GitHub 认证与 API 限额

- GitHub OAuth Device Flow（使用内置的 chipacabra OAuth 应用）以及个人访问令牌后备方案；点击登录会自动在浏览器打开并显示一次性代码。
- 令牌保存在 macOS Keychain 或 Windows 凭据管理器中；`GITHUB_TOKEN` 和 `GH_TOKEN` 仍作为环境变量后备。密钥不会进入配置文件、日志、诊断或同步文件。
- 新的 **Settings** 对话框：GitHub 登录、输入令牌、显示账号登录名和 API 剩余配额、退出登录。
- 统一的 GitHub 客户端报告认证与限流错误及重置时间；`cpc auth login|status|logout` 和 `cpc doctor` 使用同一账号。

### 配置同步与平台安装包

- 私有 GitHub Gist 同步：设置中的 **Sync across machines** 可启用、关联、立即同步或断开；GUI、CLI、TUI 会在检查前自动拉取，并在 `learn`/skip 后推送。冲突会列出且不会覆盖任一方配置。
- 规则中的 `assets` 映射保存按平台/架构区分的安装包模式（`macos-aarch64`、`windows-x86_64` 等）；旧的 `asset` 仍兼容。GitHub 发布优先选择当前 CPU 架构。
- `cpc sync` 除 `--remote` 外还支持 `--gist` 和 `--id <gist-id-or-url>`。
- 文档和 README 已更新为英语、俄语和中文。

## v0.4.0 - 2026-12-18

重要版本：日常使用体验、后台检查、可撤销的安全清理以及新的来源。

- **发布说明**来自 GitHub Releases、Sparkle 和 Mac App Store（`cpc show`、TUI `n`、GUI **i**）。
- 按规则跳过版本（`cpc skip`/`unskip`、GUI **Skip**、TUI `i`）。
- 安装失败时检测**阻塞进程**；CLI `--close-blockers`、TUI `c`、GUI **Close & retry**。
- **没有更新来源的应用**（`cpc scan --unmanaged`，GUI 的 **No update source** 区域和 **Find source**）。
- **托盘/菜单栏计数器**：图标标题和提示显示更新数量，菜单包含 **Open chipacabra**、**Check for updates (N)** 和 **Quit chipacabra**；关闭窗口会隐藏到托盘。
- **`cpc doctor [--json]`**、带退出码 0/10/1 的 `cpc check --json`、`last-check.json`、`history.json` 和 `cpc history`、每日定时任务（LaunchAgent / Task Scheduler）、系统通知、`cpc auto --mode notify|auto`、`auto = true` 白名单和 `cpc upgrade --auto`。
- **隔离区与撤销**：删除的文件和 `.reg` 导出保存在 `<cache>/chipacabra/quarantine/<op-id>/`；`cpc undo [op-id]` 和 GUI **Undo** 可恢复最近一次清理。7 天或 512 MB 后自动清理。
- **残留说明**：原因、大致大小和风险（`safe`、`review`、`risky`）；`cpc leftovers [--json]`；可发现孤立自启动项和 macOS `~/Library` 数据（仅 review）。
- **新来源**：Scoop、Chocolatey、Microsoft Store（`winget --source msstore`）和 MacPorts；更新了来源合并优先级。
- Windows 和 macOS 的卸载/清理在可行时使用隔离区；文档更新为三种语言。

## v0.3.1 - 2026-12-18

- 没有 Windows Update 版本的驱动和更新行现在显示 `latest` 和发布日期，而不是溢出标题。
- 恢复驱动卸载：第三方驱动包通过一次 UAC 提示运行 `pnputil /delete-driver <oemNN.inf> /uninstall /force`；没有已安装包的更新提议会在 Windows Update 中隐藏。
- 卸载预览只显示有意义的说明；加强清理并更新三种语言文档。

## v0.3.0 - 2026-12-18

- **WSL2 卸载与残留**：按包显示卸载预览，清理残留配置和孤立包。
- 通过 Windows Update Agent 的 **Windows 驱动来源**，比较已安装驱动并且只需一次 UAC 提示。
- **配置同步**（`cpc sync --remote <path>` / `CHIPACABRA_SYNC_PATH`），支持三方合并与冲突报告。
- **可靠的 Windows 卸载**：机器级应用通过一个提权助手卸载；MSI 1605 错误回退为直接清理；根据卸载程序路径推断安装目录；记录操作日志。
- **GUI 刷新**：带真实阶段的全宽进度条、扁平单块布局、搜索移到来源过滤旁、默认折叠的 WSL/Leftovers 区域、不再显示重复关闭按钮。

## v0.2.0 - 2026-12-18

- 通过 `apt`、`dnf`、`pacman` 和 `zypper` 的 **WSL2 包更新**；一个发行版失败不会影响其他发行版。
- **GUI 中的 WSL 区域**：计数、包管理器和每个发行版的更新按钮；主 Update 和 Select all 只作用于主机应用。
- 孤立卸载条目和损坏快捷方式的 **Leftovers 清理**，带删除和确认；过时条目不再出现在更新列表。
- Windows GUI 中的**卸载预览和执行**；CLI/TUI 显示 `wsl:<distro>` 更新和 leftover 行。

## v0.1.1 - 2026-12-18

- **Mac App Store 可靠性**：如果 `mas` 在下载后卡住，用 `/usr/sbin/installer` 安装保存的 `.pkg`，恢复 receipt 并验证安装版本；停止残留的 `mas` 进程。
- 缺少 `mas` 时通过 Homebrew 自动安装；修复管理员权限下 `mas` 的运行环境。
- 失败的更新保留可重试，成功的行立即从列表移除；Sparkle 重试并使用缓存后备；GUI 增加来源过滤、全宽错误、长版本和逗号分隔版本处理以及更大的垃圾桶图标。

## v0.1.0 - 2026-12-17

- 首个公开版本：Windows 扫描器（注册表、Program Files、AppX/MSIX）、`winget` 来源、GitHub Releases 来源和 `cpc learn` 规则、安装程序验证、CLI 和 TUI；二进制重命名为 `cpc`。
- macOS 支持：`.app`/Spotlight/`system_profiler` 清单、Homebrew cask 和 formula、Mac App Store、Sparkle appcast、原生应用图标、带可选残留和一次管理员提示的 macOS 卸载预览。
- Windows 和 macOS 的桌面 GUI（Tauri v2 + SolidJS），使用不透明窗口和 macOS 原生 overlay 标题栏；`apps.toml` 配置文件和为同步准备好的结构。
