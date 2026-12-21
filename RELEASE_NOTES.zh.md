# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.8.1

后台 WSL2 检查与详细进度窗口、更新后更顺畅的列表，以及更可靠的 Windows 更新与卸载清理。

### WSL2 与 GUI

- WSL2 检查现在在主机应用列表加载完成后于后台运行，窗口可立即使用，无需等待 WSL2 包。刷新时会丢弃过期的后台结果。
- 页脚显示旋转的 WSL2 进度指示器（即使 Windows 关闭动画也会旋转），包含当前阶段和百分比。点击可打开详细进度窗口，查看阶段记录和错误。
- 成功更新的主机应用会立即移入 **Up to date**，并显示新版本、显示名称和来源，而不是等到下次刷新前消失。

### Windows 更新与卸载

- 修复了 Windows 提权卸载在卸载程序写入 stderr 但退出码为 0 时误报失败的问题；注册表清理将已删除的键视为成功，路径清理会短暂重试以适配异步 NSIS 卸载程序。
- 提权的 PowerShell 辅助脚本改为隐藏启动，卸载和包管理器更新时不再闪现控制台窗口。
- Chocolatey 的 MSI 更新（包括 `nodejs`/`nodejs.install`）会传递 Restart Manager 属性，避免 Windows Installer 因等待重启无法重启的进程而卡住近一分钟。页脚在安装或卸载期间也会显示旋转指示器。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
