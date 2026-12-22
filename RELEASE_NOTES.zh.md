# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.13.0

WSL2 应用、进度和清理，更顺畅的批量卸载对话框，以及更可靠的 WSL2、winget 和 pip 更新。

### 主要更新

- 应用标签页新增 WSL2 区域，按发行版列出系统包管理器和全局生态中已安装的软件包，显示包管理器、版本和可用更新，并可选择进行批量卸载。
- WSL2 更新报告下载和安装阶段及传输速度；清理标签页提供 APT、DNF、Pacman、Zypper、npm、pip、Cargo、gem 和 Go 的 WSL2 缓存与未使用包清理。
- 批量卸载对话框保持卡片高度并可滚动，不再折叠成空白条。
- WSL2 pip 检查忽略发行版管理的 Python 包，WSL2 npm 更新固定为兼容版本，避免了 RECORD 和 EBADENGINE 错误。
- 诊断可解码 UTF-16 控制台输出，`wsl.exe --status` 显示正常；winget、注册表扫描和 Roblox 也更好地处理重复版本和用户范围包。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
