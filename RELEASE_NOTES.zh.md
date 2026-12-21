# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.9.1

更新新版桌面 GUI 的高分辨率截图，精简多语言 README，并修复文档站链接重写。

### 文档与 GUI 细节

- 使用新版三栏 GUI 的高分辨率截图替换旧截图（`overview-dark`、`overview-light`、`wsl2`、`cleanup`、`apps`）。
- 精简 `README.md`、`README.ru.md` 和 `README.zh.md`，加入自适应浅色/深色主题的主图、可折叠截图画廊，并将详细内容统一指向 `docs/` 与文档站。
- 更新 `scripts/build-docs-site.mjs`，在构建文档站时正确重写 HTML `<img src>` / `<source srcset>` 与嵌套徽章链接。
- 将 GUI 侧边栏版本标签更新为 `v0.9.1`。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
