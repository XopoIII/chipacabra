# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.17.2

本地化截图与 TUI 细节打磨版本。

### 主要更新

- 为英文、俄文和简体中文新增全新高 DPI 截图（`docs/screenshots/{en,ru,zh}/`），覆盖桌面 GUI（One Dark / One Light 更新页、WSL2、清理、应用）和交互式 `cpc tui`（One Dark / One Light 更新页、清理、应用）。
- 新增可复现的截图生成脚本（`scripts/gen-screenshots.mjs`），渲染真实 SolidJS GUI 与真实 `ratatui` 帧，并使用原生 `.app` 图标。
- 重写三种语言的 README 截图展示区：带主题自适应切换的 GUI 与 TUI 主视觉，以及可折叠图库。
- TUI 左侧导航栏从 22 列加宽到 24 列，避免宽布局下清理大小徽章（`610.0 MiB`）被截断。

### 重要

- macOS 应用仅使用 ad-hoc 签名，Windows 安装程序未签名也未公证，因此 Gatekeeper 和 SmartScreen 可能会警告。安装程序不会自动更新任何内容。
