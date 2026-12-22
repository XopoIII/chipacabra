# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.16.1

一键安装现在会同时提供完整的桌面应用和 `cpc` CLI。

### 主要更新

- GitHub Releases 现在与 `cpc` 一起发布桌面 GUI：适用于 macOS Apple Silicon 和 Intel 的 `chipacabra.app` 归档（ad-hoc 签名）以及 Windows x64 的当前用户 NSIS 安装程序。workflow 会根据标签校验所有项目版本，检查 macOS 包元数据，对 macOS 应用进行 ad-hoc 签名，并对 CLI 和 GUI 资源进行来源证明。
- `install.sh`（macOS）和 `install.ps1`（Windows）现在会安装桌面应用和 `cpc`，在修改系统前用 `SHA256SUMS` 校验两个归档，并在安装后询问要启动桌面应用、`cpc tui` 还是什么都不启动。`CHIPACABRA_LAUNCH` 可直接选择 `gui`、`tui` 或 `none` 跳过询问，`CHIPACABRA_NO_LAUNCH=1` 跳过询问，`CHIPACABRA_APP_DIR` 可更改 macOS 应用目录。
- 英文、俄文和中文的 README、FAQ、GUI 与开发指南说明了新的下载、安装位置和启动询问。

### 重要

- macOS 应用仅有 ad-hoc 签名，Windows 安装程序未代码签名或公证，因此 Gatekeeper 和 SmartScreen 可能会警告。安装程序不会自动更新任何内容。
