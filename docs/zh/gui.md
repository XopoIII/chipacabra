# 桌面 GUI 与卸载

[English](../gui.md) · [Русский](../ru/gui.md) · 简体中文

桌面窗口位于 `crates/chipacabra-gui`：Tauri v2 宿主以及 `ui/` 中的 SolidJS 2 + Vite 前端。它是独立的 workspace，避免 Tauri/WebView 依赖进入核心 crate。

## 构建和运行

需要：Rust 工具链、Node.js 22.12 或更高版本（CI 使用 Node 24）以及 Tauri 平台前置条件（Windows 上的 WebView2，macOS 上的 Xcode 命令行工具）。

```sh
cd crates/chipacabra-gui/ui
npm install
cd ..
./ui/node_modules/.bin/tauri dev        # 开发（macOS / Linux / Git Bash）
./ui/node_modules/.bin/tauri build      # 打包
```

在 Windows cmd 或 PowerShell 中使用 `ui\node_modules\.bin\tauri.cmd dev`。Tauri 配置为 `crates/chipacabra-gui/tauri.conf.json`；启动前会在 `ui/` 中运行 `npm run dev` 或 `npm run build`。打包目标为 `app`：`tauri build` 在 `target/release/bundle/macos` 生成 macOS `.app`。

前端测试：

```sh
cd crates/chipacabra-gui/ui
npm test
npm run test:coverage
```

## 窗口

- 单个无边框、不透明窗口（默认 580×680，最小 480×520），使用纯色 `#f3f3f3`/`#202020` 背景和系统浅色/深色变量。故意关闭透明度：它会牺牲文字的次像素抗锯齿。macOS 上窗口使用原生 overlay 标题栏。
- 视觉参考是 Windows 11 开始菜单。顶栏显示 `chipacabra` 和一个按需展开搜索框的搜索按钮；来源过滤菜单位于全选旁边。
- 更新是固定网格的水平列表：原生/字母图标、名称、来源、已安装版本及发布日期、箭头、可用版本及发布日期和卸载按钮。`+` 之后的构建元数据在行中隐藏但仍保留在提示中。来源知道日期时显示日期（`YYYY-MM-DD`）。
- 两列的 Activity 列表记录安装、卸载和残留清理；底部显示状态和一个强调样式的 **Update N** 按钮。失败的更新留在列表中并可重试。
- 每行有一个 **Skip** 操作，将提供的版本加入规则的 `skip` 列表。来源提供发布说明（GitHub、Sparkle、App Store）时还会显示 **i** 按钮，打开发布说明、日期和链接。若安装因进程运行而失败，通知会指出阻塞进程并提供 **Close & retry**。
- **No update source** 区域列出没有任何来源可更新的已安装应用；`?` 按钮解释为什么没有来源，**Find source** 打开 GitHub 仓库选择器。对话框显示按匹配度排序的候选（描述、星标、语言、最后推送时间、archived/fork 标记）以及 GitHub 链接或 `owner/repo` 输入框。选择仓库后会预览最新发布版和当前平台兼容的安装包；可选的安装包下拉框会把显式选择的包保存到当前 `os-arch` 的 `assets` 中（自动选择不固定安装包）。只有验证通过后，**Add source** 才通过 `learn` 写入规则。
- 启动时 Activity 列表从 `history.json`（`cpc history`）加载；底部诊断徽标汇总 `cpc doctor` 结果，点击后打开面板显示每项检查的状态、详情和 **Check again** 按钮，提供方检查错误也会列出详情。
- 底部齿轮按钮打开 **Settings**。**GitHub** 区域支持 OAuth Device Flow 登录（显示一次性代码并打开 GitHub）或粘贴个人访问令牌，显示登录名和 API 剩余配额，并可退出。令牌保存在系统钥匙串中，不会进入配置文件或同步文件。下方的 **Sync across machines** 区域可启用私有 GitHub Gist、通过 Gist id/URL 关联已有 Gist、执行 **Sync now** 或断开连接。已连接的 Gist 显示链接、上次同步时间和规则计数；**Delete Gist** 是带确认的独立操作，会删除 GitHub 上的 Gist。冲突逐行显示。启用后应用会在检查前拉取，并在 `learn` 和修改跳过版本后推送；拉取失败显示 **Profile sync failed** 通知且不会阻塞更新列表。
- 残留行显示检测原因、大致大小和风险标记（review 项）；区域标题显示将释放的总空间。隔离区有记录时底部会出现 **Undo** 按钮，用于恢复最近一次清理（`cpc undo`）。
- 应用驻留在系统托盘/菜单栏中并显示实时更新计数：macOS/Linux 面板在图标标题中显示数字，Windows 在工具提示中显示，所有平台的菜单项为 **Check for updates (N)**。左键单击图标会打开并聚焦窗口；菜单包含 **Open chipacabra**、**Check for updates** 和 **Quit chipacabra**。关闭窗口会将其隐藏到托盘而不是退出；请使用托盘菜单中的 **Quit chipacabra** 退出。
- 配置文件首先读取本地 `apps.toml`，否则在 macOS 上读取 `~/Library/Application Support/dev.chipacabra.gui/apps.toml`。

## WSL 区域

WSL2 更新不会混入主机列表。它们显示在下方，按发行版分成默认折叠的单独区域，包含管理器名称、计数器和自己的 **Update N in <distro>** 操作。每行显示 `WSL · <管理器>`，存在变体目标时也会显示（例如 nvm Node 版本）。主 **Update** 按钮和 **Select all** 只作用于主机应用。WSL 软件包可以从展开列表中通过包管理器或生态命令预览来卸载；通过 GitHub 安装的 WSL 包需手动管理。见 [WSL2 更新](wsl.md)。

## 卸载预览

选择卸载会先打开预览和内联确认。

- **Windows**（`portable_plan`）：显示根据 `QuietUninstallString`、MSI 产品代码或适配后的 `UninstallString` 得到的卸载程序命令（`msiexec`、Inno Setup、NSIS，或使用 `Get-AppxPackage ... Remove-AppxPackage` 的 AppX 命令）。卸载程序成功后，chipacabra 会删除仍存在的原卸载注册表键、安装目录（仅严格位于 Program Files / LocalAppData Programs 或 `/Applications` 根目录内）、匹配的顶层临时条目和匹配的 `.lnk` 快捷方式。
- **Windows 驱动程序**：当设备绑定了第三方驱动包时，预览会显示 `pnputil /delete-driver <oemNN.inf> /uninstall /force`。如果更新只是没有已安装第三方包的提议，预览会说明确认后将在 Windows Update 中隐藏该提议。两个操作都需要一次 UAC 提示；移除驱动包可能会导致设备在 Windows 重新安装驱动前无法工作。
- **macOS**：按类型预览发现的残留——缓存、偏好设置、Application Support、容器、Group Containers、应用脚本、已保存状态、HTTP 存储、WebKit 数据、日志、launch agents/daemons、privileged helpers、临时文件、安装收据、隐私权限以及 cask zap 项。有风险的共享项默认不勾选并带有标记；只删除选中的项目，涉及系统文件夹时只请求一次管理员权限。
- 卸载程序失败会在清理前停止。安全安装根目录之外的路径报告在 `kept_paths`，尽力清理失败报告在 `warnings`。

## Leftovers 区域

孤立的卸载条目（记录的文件已消失）、开始菜单和桌面上的损坏 `.lnk` 快捷方式、WSL 残留配置或孤立包、孤立自启动项（LaunchAgents/daemons、Windows Run 值和计划任务）以及 `~/Library` 或 Windows `AppData` 下仅供复核的应用数据都显示在 **Leftovers** 区域；仅复核数据也可通过 `cpc orphans` 单独查看。它们不会出现在更新列表中。每一行有带内联确认的垃圾桶操作；清理会删除过时的注册表键、安全根目录内的残留目录、匹配的临时文件和快捷方式。权限不足时显示警告并保留该行以便重试。CLI 中 `cpc check` 以 `leftover` 行输出相同项目。
