# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.17.3

清理安全与界面响应性版本。

### 主要更新

- GUI 和 TUI 中的应用与更新搜索现在只匹配应用名称和包 ID；按来源筛选仍由独立的来源过滤器负责。
- GUI 可以逐条规则解决配置同步冲突，WSL 更新操作已右对齐。
- 清理按钮保持响应：结果立即显示，维护大小只在后台为受影响的来源重新计算，操作后的检查不再锁定界面。
- 维护操作可以展开查看每条精确路径及其大小，并可为每条路径单独确认清理。
- macOS 系统日志清理现在使用受支持的 `/usr/bin/log erase --all` 命令；受保护的 CoreSimulator dyld 缓存清理项已移除，管理员错误显示更清晰。

### 重要

- macOS 应用仅使用 ad-hoc 签名，Windows 安装程序未签名也未公证，因此 Gatekeeper 和 SmartScreen 可能会警告。安装程序不会自动更新任何内容。
