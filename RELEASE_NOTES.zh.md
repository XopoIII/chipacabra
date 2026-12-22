# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.11.0

带实时进度和停止控制的来源清理、更安全的版本比较，以及更可靠的 gem、pip 和 Cargo 更新。

### 主要更新

- 清理标签页为活动来源提供缓存和旧安装清理：Homebrew、npm、pip、Cargo、RubyGems、App Store、GitHub 和旧的 chipacabra 日志，并提供预览、大小和确认。清理操作和批量删除残留项在底栏显示实时进度，停止按钮会保留已完成的部分结果。
- 残留项移到来源清理上方，支持删除全部和按组删除；加载清理选项时显示带加载动画的占位块。
- 版本排序正确处理混合字母数字预发布版本，修复 Tunnelblick 等 beta 应用被误报降级的问题。Sparkle 按构建版本选择 appcast 项，修复 Ghostty 异常旧版本字符串造成的误报更新。
- Cargo 更新保留安装时的 features（`--features cli`），重型构建最长等待 60 分钟并验证已安装版本。gem 优先使用 Homebrew Ruby，通过用户安装或管理员授权处理受保护目录，检测返回码为 0 的 `RubyGems` 错误并验证结果。pip 自升级处理 Homebrew 管理的 pip 和旧元数据。
- 窄窗口下底栏进度条移到文字下方，不再遮挡下载速度；Touch ID 设置会在需要时引导开启完全磁盘访问权限。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
