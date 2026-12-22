# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.14.0

优化的应用手风琴与筛选器、更全面的 Windows 清理，以及更可靠的 WSL 和生态更新。

### 主要更新

- 应用标签页现在支持 **All / Up to date / WSL2 / No source** 筛选，工具栏来源筛选器也包含 **WSL2** 和 **No source**。**WSL2** 和 **No source** 改为停靠在操作栏上方的可折叠手风琴，标题始终可见，内部行宽与主机应用一致；WSL2 行直接显示所属发行版。
- 清理范围新增 Windows 浏览器配置文件缓存、Zed/VS Code/TabNine 缓存、崩溃转储和日志、npm 与 GUI WebView 缓存，以及通过一次管理员授权清理 Windows Update、传递优化和错误报告缓存。WSL2 清理新增 nvm 下载缓存、uv 缓存、pnpm 存储和 goimports 缓存操作。
- 清理操作的内联确认保持确认按钮位置不变，取消叉号显示在按钮左侧的预留位置。
- nvm 更新在迁移全局包后会移除被替换的 Node 版本，修复 Node.js 反复提示更新的问题；WSL2 的 nvm 卸载会先切换到其他版本，WSL2 pip 更新使用 `--ignore-installed` 重试，Go 工具使用 `go version -m` 记录的路径安装。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
