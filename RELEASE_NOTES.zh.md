# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.12.0

更全面的磁盘清理、存储占用分析命令以及更安全的残留项检测。

### 主要更新

- 来源清理现在也会删除 Rust `target/` 构建目录、浏览器和编辑器缓存、旧的临时文件和用户日志。在 macOS 上只需一次管理员授权即可清理 CoreSimulator dyld 缓存和系统诊断日志。
- 新命令 `cpc storage` 显示指定路径下最大的目录和文件（`--path`、`--limit`、`--files`、`--json`）。
- 隔离区在启动时自动按 7 天 / 512 MB 清理；按文件年龄过滤的清理操作在预览时只统计真正会被删除的文件。
- macOS 孤立数据扫描现在会忽略已安装应用的 helper bundle 和 chipacabra 自身数据，不再把仍在使用的应用数据列为可清理项。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
