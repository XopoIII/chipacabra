# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.9.0

桌面 GUI 重构、Roblox 提供程序、Ghostty 自动更新以及更清晰的 GitHub 来源预览。

### 桌面 GUI 重构

- 新的三栏窗口（默认 960×660，最小 600×520）：导航栏、统一工具栏、底部操作栏以及可在小于 840 px 时滑出的右侧 Inspector；支持 System / Dark / Light 主题。
- 模块化 SolidJS 界面和详细的 Inspector：发布者、可复制的来源与包 ID、发现来源、bundle ID、安装路径及在文件管理器中显示、原始版本、可复制的 `cpc` 命令以及带发布页面链接的 release notes。
- **Apps** 通过分段过滤合并 **Up to date** 与 **No update source**；卸载预览现在也支持已是最新和已跳过的应用，而不仅是待更新应用。新增 Environment diagnostics 的 **Fix all**、快捷键以及更安全的 URL/路径 shell 命令。
- **Cleanup** 按类别分组残留项，显示可回收总空间、风险标签并支持行内删除；修复长列表被裁剪而无法滚动的问题。
- WSL2 后台检查合并 skipped、up-to-date、leftover 和 unmanaged 结果，并在详细对话框中显示进度错误。

### 来源与提供程序

- Windows 版 **Roblox** 提供程序（Player 和 Studio）：读取已安装产品二进制版本，查询 Roblox LIVE client-version API，从 `setup.rbxcdn.com` 下载对应版本的安装程序，并在运行前验证 Authenticode。`winget` 跳过 Roblox 引导程序包。
- macOS 上的 **Ghostty** 即使在代码中选择 feed 也会被识别为 Sparkle 应用：存在 `SUPublicEDKey` 时，chipacabra 使用官方稳定 appcast `https://release.files.ghostty.org/appcast.xml`。appcast 解析器也支持 `sparkle:fullReleaseNotesLink`。
- GitHub 仓库预览将缺失的 `/releases/latest`（HTTP 404）视为没有已发布版本，并显示可操作的警告，而不是 HTTP 404 错误。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
