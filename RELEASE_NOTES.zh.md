# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.16.2

共享应用层和面向控制台工作流的完整终端工具集。

### 主要更新

- 新增 `chipacabra-app`，共享检查、安装、清理、维护、卸载、诊断、GitHub 认证、Gist 同步和计划任务用例；CLI、TUI 和 GUI 现在共享编排、事件、取消和 DTO。
- 新 CLI 命令 `cpc clean`、`cpc maintenance`、`cpc uninstall`、`cpc quarantine` 和 `cpc doctor --fix`，支持计划预览、`--dry-run`、`--yes` 和 `--json`；非 TTY 环境下破坏性命令需要 `--yes`。
- `cpc tui` 扩展到 Updates、Apps、Cleanup、Maintenance、Activity 和 Doctor 分区，支持确认、取消操作、卸载、带包管理器和可选资产的来源搜索、残留清理/撤销以及安全的 doctor 修复。
- GUI 的清理、维护、doctor 修复、GitHub 认证、Gist 同步、来源搜索和单项卸载使用共享服务。

### 重要

- macOS 应用仅有 ad-hoc 签名，Windows 安装程序未代码签名或公证，因此 Gatekeeper 和 SmartScreen 可能会警告。安装程序不会自动更新任何内容。
