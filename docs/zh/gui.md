# 桌面 GUI 与卸载

[English](../gui.md) · [Русский](../ru/gui.md) · 简体中文

桌面窗口位于 `crates/chipacabra-gui`：Tauri v2 宿主以及 `ui/` 中的 SolidJS 2 + Vite 前端。它是独立的 workspace，避免 Tauri/WebView 依赖进入核心 crate。

## 安装

README 中的快速开始命令会从 GitHub Releases 同时安装桌面应用和 `cpc` CLI。在 macOS
上，`chipacabra.app` 会被复制到 `/Applications`（当 `/Applications` 不可写时使用
`~/Applications`）。在 Windows 上，当前用户的 NSIS 安装程序会创建开始菜单和桌面快捷方式。在 Linux 上，`install.sh` 会把 `cpc` 和 `chipacabra-gui` 安装到 `~/.local/bin`，并在 `~/.local/share/applications` 添加桌面条目；同时也会发布 `.deb` 包。
安装完成后，两个脚本都会询问要启动桌面应用、`cpc tui` 还是什么都不启动；设置
`CHIPACABRA_LAUNCH=gui|tui|none` 可跳过询问。macOS 应用仅有 ad-hoc 签名，Windows 安装程序和 Linux 归档未签名，因此 Gatekeeper 和 SmartScreen 可能会警告。

## 构建和运行

需要：Rust 工具链、Node.js 22.12 或更高版本（CI 使用 Node 24）以及 Tauri 平台前置条件（Windows 上的 WebView2，macOS 上的 Xcode 命令行工具；Linux 上需要 `libwebkit2gtk-4.1-dev`、`libgtk-3-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev`、`patchelf`、`libxdo-dev` 和 `libssl-dev`）。

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # 开发（macOS / Linux / Git Bash）
./ui/node_modules/.bin/tauri build      # 打包
```

在 Windows cmd 或 PowerShell 中使用 `ui\node_modules\.bin\tauri.cmd dev`。Tauri 配置为 `crates/chipacabra-gui/tauri.conf.json`；启动前会在 `ui/` 中运行 `npm run dev` 或 `npm run build`。打包目标为 `app`：`tauri build` 在 `target/release/bundle/macos` 生成 macOS `.app`；在 Windows 上 `tauri build --bundles nsis` 会在 `target/release/bundle/nsis` 生成 NSIS 安装程序；在 Linux 上 `tauri build --bundles deb` 会在 `target/release/bundle/deb` 生成 `.deb`。

前端测试：

```sh
cd crates/chipacabra-gui/ui
npm test
npm run test:coverage
```

## 窗口

- 单个不透明桌面窗口（默认 960×660，最小 600×520），采用 Obsidian Minimal 主题（深色 `#0e0e13` / 浅色 `#f4f4f8`），并在 **Settings** 中提供 **System / Dark / Light** 切换。故意关闭透明度以保留 WebView2 的次像素文字抗锯齿。macOS 上窗口使用原生 overlay 标题栏与可拖拽区域。
- 三栏布局：左侧 **Navigation rail** 显示 **Updates**、**System**、**Apps**、**Cleanup** 与 **Activity** 的实时计数（以及 WSL2 后台扫描进度、**Undo cleanup**、**Doctor** 和 **Settings**）；中间工作区包含统一工具栏（实时搜索、来源过滤、平铺/按来源分组、刷新）与底部操作栏；右侧 **Inspector** 面板在窗口窄于 840 px 时自动切换为滑出抽屉。
- **System** 是独立的顶级分区，列出操作系统更新：Windows Update 与驱动、macOS `softwareupdate`、Linux 发行版软件包与固件、Flatpak 运行时。系统更新可单个或批量安装并在 Inspector 中查看，但不能跳过或卸载，且不受配置文件跳过规则影响。已安装或已暂存、仅需重启即可完成的更新会标记为**等待重启**，并禁用勾选和重复安装。
- 键盘快捷键：`/` 或 `⌘K`/`Ctrl+K` 聚焦搜索，`1`–`5` 切换分区（Updates、System、Apps、Cleanup、Activity），`⌘R`/`Ctrl+R` 刷新检查，`Esc` 关闭弹窗、菜单或滑出面板。
- 启动时自动检查更新。有新的桌面版本时，横幅提供带进度下载安装并重启应用；已安装 `cpc` 的更新检查在后台进行并在设置中显示。自动检查失败不打扰用户，手动检查会显示错误。
- 点击行会在 **Inspector** 中展示详情而不改变勾选状态；复选框用于批量安装主机更新，每行还提供快捷 **Update** 与 **Skip** 操作。版本号采用等宽字体和等宽数字，`+` 后的构建元数据在行中隐藏并在 Inspector 中保留，主版本升级（major）会高亮提示。
- **Inspector** 展示来自 `chipacabra-core` 的完整元数据：发布者、来源与可一键复制的 package ID、发现方式、bundle ID、带 **Reveal in file manager** 的安装路径、原始版本、可复制的 `cpc update` CLI 命令，以及内联发布说明与 **Open release page** 按钮。待更新应用和 **Up to date** 应用均可从 Inspector 卸载。
- **Apps** 分区通过分段筛选（`All` / `Up to date` / `WSL2` 或 Linux 上的 **System** / `No source`）统一展示 **Up to date**、**WSL2** 和无更新来源的应用；工具栏的来源筛选器也在主机来源旁提供 **WSL2**（Linux 上为 **System**）和 **No source**。在 Linux 上，**System** 手风琴列出 `linux · apt` 等发行版软件包。主机应用在主区域滚动，**WSL2**（每行显示所属发行版）和 **No source** 作为可折叠手风琴停靠在底部操作栏上方，标题始终可见，内部行宽与主机应用一致。无来源应用会说明原因并提供 **Find source**，支持包管理器候选、按匹配度排序的 GitHub 仓库及手动 URL/`owner/repo` 预览与平台安装包选择。仅在验证通过后 **Add source** 才通过 `learn` 写入规则。
- **Cleanup** 分区列出检测到的残留项、原因、大致大小、风险标记及可清理总空间；清理后进入隔离区，隔离区在启动时自动按 7 天 / 512 MB 清理，左侧栏提供 **Undo cleanup**（`cpc undo`）。下方的 **Source cleanup** 用于清理来源缓存、旧包版本和日志、Cargo `target/` 构建目录、浏览器与编辑器缓存、用户临时目录中超过 7 天的文件以及用户日志；模拟器 dyld 缓存和系统诊断日志只需一次管理员授权；在 Linux 上提供 APT/DNF/Pacman/Zypper 缓存和未使用软件包、未使用的 Flatpak 运行时以及 `~/.cache/chipacabra-gui` 下的 GUI 缓存。
- **Activity** 启动时从 `history.json`（`cpc history`）加载，记录安装、卸载、跳过版本和清理操作，可在 Inspector 查看详情并提供 **Reveal log**。若因进程运行导致安装失败，横幅会标出阻塞进程并提供 **Close & retry**。
- 点击左侧栏 **Doctor** 打开 **Environment diagnostics**，显示每项 `cpc doctor` 检查状态、详情与 **Check again**；提供方错误以可展开警告条显示。
- **Settings** 包含 **Appearance**（System / Dark / Light 主题以及像素吉祥物 **图标颜色**：自动单色 / 薄荷绿 / 珊瑚橙 / 电光蓝，实时更新侧栏图标、macOS 程序坞与菜单栏模板图标，以及 Windows/Linux 托盘和窗口图标，并与 TUI 和 CLI 共享）、**Language**（System / English / Russian / Simplified Chinese）、**GitHub**（OAuth Device Flow 登录、个人访问令牌、登录名与 API 配额、退出；令牌仅存于系统钥匙串）、**Sync across machines**（启用或关联私有 GitHub Gist、**Sync now**、**Disconnect** 以及需确认的 **Delete Gist**）和更新：桌面应用本身（Windows/macOS 使用签名的 Tauri updater，Linux 使用已签名发布清单）以及已安装的 `cpc` CLI 可执行文件，均显示当前和可用版本、下载进度及安装按钮。界面默认跟随系统语言，不支持的系统语言回退为英语，手动选择保存在本地；所有 GUI 文本及后端生成的提示会立即更新。在 Linux 上管理员授权使用 `pkexec`（从终端启动时使用 `sudo`）。macOS 上的 **Touch ID** 卡片可在 `/etc/pam.d/sudo_local` 中启用 `pam_tid.so`，让管理员授权和 App Store 更新改用指纹确认；未启用时仍使用密码。选中的 App Store 更新共用一个管理员授权提示，失败的更新保留在列表中并显示包含具体错误的汇总横幅。启用同步后在检查前拉取、在 `learn` 和修改跳过版本后推送；拉取失败显示 **Profile sync failed** 通知且不阻塞更新列表。
- 应用驻留在系统托盘/菜单栏中并显示实时更新计数：macOS/Linux 面板在图标标题中显示数字，Windows 在工具提示中显示，所有平台的菜单项为 **Check for updates (N)**。左键单击图标会打开并聚焦窗口；菜单包含 **Open chipacabra**、**Check for updates** 和 **Quit chipacabra**。关闭窗口会将其隐藏到托盘而不是退出；请使用托盘菜单中的 **Quit chipacabra** 退出。
- 配置文件首先读取本地 `apps.toml`，否则在 macOS 上读取 `~/Library/Application Support/dev.chipacabra.gui/apps.toml`。

## WSL 区域

WSL2 更新不会混入主机列表。它们显示在下方，按发行版分成默认折叠的单独区域，包含管理器名称、计数器和自己的 **Update N in <distro>** 操作。在 **Apps** 中，已安装的 WSL2 软件包收纳在停靠于操作栏上方的 WSL2 手风琴中并按发行版分组；每行显示 `WSL · <管理器>`，存在变体目标时也会显示（例如 nvm Node 版本）。主 **Update** 按钮和 **Select all** 只作用于主机应用。WSL 软件包可以从展开列表中通过包管理器或生态命令预览来卸载；通过 GitHub 安装的 WSL 包需手动管理。见 [WSL2 更新](wsl.md)。WSL2 仅限 Windows；在 Linux 上同一手风琴标为 **System**，列出发行版软件包。

## 卸载预览

选择卸载会先打开预览和内联确认。清理操作的内联确认把取消叉号放在确认按钮左侧的预留位置，使按钮的位置和尺寸保持不变。

- **Windows**（`portable_plan`）：显示根据 `QuietUninstallString`、MSI 产品代码或适配后的 `UninstallString` 得到的卸载程序命令（`msiexec`、Inno Setup、NSIS，或使用 `Get-AppxPackage ... Remove-AppxPackage` 的 AppX 命令）。卸载程序成功后，chipacabra 会删除仍存在的原卸载注册表键、安装目录（仅严格位于 Program Files / LocalAppData Programs 或 `/Applications` 根目录内）、匹配的顶层临时条目和匹配的 `.lnk` 快捷方式。
- **Windows 驱动程序**：当设备绑定了第三方驱动包时，预览会显示 `pnputil /delete-driver <oemNN.inf> /uninstall /force`。如果更新只是没有已安装第三方包的提议，预览会说明确认后将在 Windows Update 中隐藏该提议。两个操作都需要一次 UAC 提示；移除驱动包可能会导致设备在 Windows 重新安装驱动前无法工作。
- **macOS**：按类型预览发现的残留——缓存、偏好设置、Application Support、容器、Group Containers、应用脚本、已保存状态、HTTP 存储、WebKit 数据、日志、launch agents/daemons、privileged helpers、临时文件、安装收据、隐私权限以及 cask zap 项。有风险的共享项默认不勾选并带有标记；只删除选中的项目，涉及系统文件夹时只请求一次管理员权限。
- **Linux**：预览显示所属发行版软件包（`dpkg-query -S`、`pacman -Qo` 或 `rpm -qf`），并通过包管理器卸载；Flatpak 应用使用 `flatpak uninstall`，Snap 包使用 `snap remove`，或把 `~/.local` 下的用户级桌面条目和二进制文件移入隔离区。特权命令使用 `sudo` 或 `pkexec`；chipacabra 从不以 root 运行。
- 卸载程序失败会在清理前停止。安全安装根目录之外的路径报告在 `kept_paths`，尽力清理失败报告在 `warnings`。

## Leftovers 区域

孤立的卸载条目（记录的文件已消失）、开始菜单和桌面上的损坏 `.lnk` 快捷方式、WSL 残留配置或孤立包、Linux 残留配置或孤立包（`linux-config` / `linux-orphan`）、孤立自启动项（LaunchAgents/daemons、Windows Run 值和计划任务）以及 `~/Library` 或 Windows `AppData` 下仅供复核的应用数据都显示在 **Leftovers** 区域；仅复核数据也可通过 `cpc orphans` 单独查看。它们不会出现在更新列表中。每一行有带内联确认的垃圾桶操作；清理会删除过时的注册表键、安全根目录内的残留目录、匹配的临时文件和快捷方式。权限不足时显示警告并保留该行以便重试。`risky` 项（包含用户文档、数据库、密钥或嵌套可执行文件的孤立文件夹）不会批量选中，必须逐项显式确认；如果隔离或注册表导出失败，项目会保留并显示警告，而不是永久删除。CLI 中 `cpc check` 以 `leftover` 行输出相同项目。