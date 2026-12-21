# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.7.0

Windows 和 macOS 上更准确的来源覆盖、winget 与 Microsoft Store 来源搜索以及 GUI 改进。

### 来源与无来源应用

- **No update source** 不再重复列出已出现在更新、已跳过或已是最新的应用：覆盖范围在所有提供程序运行后计算，可识别 `PowerShell` 与 `PowerShell 7.6.x` 之类的规范化重名，忽略没有来源的 ARP 条目，并过滤内置 Microsoft AppX 组件。
- 修复 `winget` 表格在宽列坍缩为单个空格时的解析（恢复 Google Chrome 等行），并修复带 Available 列的 `winget list` 行解析。
- `winget` 和 `msstore` 显式配置规则现在通过 `winget show` 直接检查包，因此可以管理未出现在 `winget upgrade` 表格中的已安装应用。
- **Find source** 会同时搜索 GitHub、winget 和 Microsoft Store 包，显示包的来源和版本候选，保存所选规则并立即检查应用。即使 GitHub 搜索失败，包候选仍然可用。
- 无来源列表中的驱动和系统组件行现在会说明更新方式：Realtek/Intel 驱动使用 Windows Update 或 OEM 支持页面，NVIDIA 驱动使用 NVIDIA App 或 nvidia.com/drivers，Steam 内容使用 Steam，系统组件使用 Microsoft Store、Windows Update、Office Click-to-Run 或 Edge 更新器。

### Desktop GUI 与 Windows

- **No update source** 现在与 WSL、Up to date、Skipped、Leftovers 和 Activity 一样可以折叠。
- 底部的诊断、刷新和设置按钮现在统一为 32x32、相同图标、悬停样式和均匀间距；底部内边距也保持对称。
- 修复 Windows 开发/运行问题：`providers::macports` 在所有平台可用且 macOS 辅助函数按 cfg 限制，`lucide-solid` 兼容层在 Windows 上为 Vite/Solid 输出 file URL，残留自启动扫描使用 `map_or_else`。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
