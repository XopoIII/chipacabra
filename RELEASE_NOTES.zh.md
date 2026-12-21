# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.9.2

三语桌面 GUI、管理员授权的 Touch ID 支持，以及更可靠的 Mac App Store、Sparkle 和清理操作。

### 主要更新

- 为界面添加英语、俄语和简体中文本地化，支持系统语言检测、设置中保存选择，并本地化后端消息。
- 为 macOS 管理员授权添加 Touch ID 支持，可在设置中一次性启用；取消时仍可回退到密码输入。
- 将选中的 Mac App Store 更新合并为一次密码/Touch ID 授权批处理，并跟踪最新的 `.pkg` 和短暂的 `receipt`。
- 提高 Sparkle 下载上限，使 Keka 等大型归档可以正常更新。
- 失败的更新保留在列表中，显示具体错误并提供“重试失败项”/“打开活动记录”操作；修复了误报阻塞和 root 清理权限错误。
- Inspector 默认显示概览，切换标签时不再自动选择第一行。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
