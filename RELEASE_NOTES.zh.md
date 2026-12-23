# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.17.0

重新设计的终端界面，带来桌面 GUI 级别的布局、主题、本地化和设置。

### 主要更新

- `cpc tui` 现在采用自适应三栏布局：带实时计数与 Doctor 状态的导航栏、中间的工具栏 / 工作区 / 操作栏，以及右侧实时检查器（按 `I` 切换）。从宽终端到 80x24 均可正常使用。
- 主题：默认 `Terminal (ANSI)`，另提供 `One Dark` 和 `One Light`；界面本地化（`System`、`English`、`Русский`、`简体中文`）；默认启用鼠标点击与滚轮，可在设置中关闭。
- Updates 与 Apps 达到与 GUI 相同的功能：来源过滤、平铺 / 按来源分组、可折叠的 WSL2 与 Skipped 区域（后台扫描 WSL2）、Apps 子标签（`All`、`Up to date`、`WSL2`、`No source`）、可勾选残留项的交互式卸载预览，以及带发布预览和资产选择的非阻塞来源查找。
- 统一的 Cleanup（残留项 + 异步缓存维护）、隔离区撤销选择器、Activity 会话日志窗口、带自动修复报告的 Doctor 弹窗，以及包含 GitHub Device Flow / PAT 认证、Gist 同步和每日计划任务的设置弹窗。

### 重要

- macOS 应用仅有 ad-hoc 签名，Windows 安装程序未代码签名或公证，因此 Gatekeeper 和 SmartScreen 可能会警告。安装程序不会自动更新任何内容。
