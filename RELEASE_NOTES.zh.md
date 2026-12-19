# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文

## chipacabra v0.5.1

更新来源、跳过版本和清理方面的修复与桌面 GUI 优化。

### 桌面 GUI

- **Up to date** 区域显示没有新版本的受管理应用、已安装版本和来源（例如 `github · owner/repo`）；添加 GitHub 来源后应用不会再消失。
- **Skipped** 区域列出配置文件中跳过的更新，并可逐个恢复版本。**Skip** 和 **Restore** 显示内联进度并阻止重复点击。
- 添加来源后只检查该应用和新规则，不重新扫描所有提供程序；更新列表、unmanaged 列表和托盘计数在本地更新。
- 清理后的 leftovers 立即消失，包括带提示信息的 review 孤立数据；已删除的条目会直接移除而不是报错。
- 操作按钮与相邻输入框高度一致。**Activity** 默认折叠，所有可折叠区域使用统一的标题样式。
- 图标改用 `lucide-solid` 按图标导入，未使用的图标会被 tree-shaking 移除。

### 更新检查

- 分别报告短版本和数字 build 的 macOS 应用（例如 AmneziaVPN `5.1.1` + build `10`）会与拼接后的发布标签（`5.1.1.10`）比较，不再错误提示更新。
- 配置和 GUI 单独保存跳过的版本，并支持恢复单个提供的版本。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
