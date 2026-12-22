# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.15.0

更准确的 Microsoft Store 版本检查，以及对自更新 Windows 组件的诚实处理。

### 主要更新

- 显式 `msstore` 配置规则现在从公开的 Microsoft Store 显示目录解析最新的兼容包版本，支持 ETag 缓存并在失败时回退到 `winget show`。更新通过 `winget install --source msstore` 安装，因为 `winget upgrade` 看不到 Store 目录版本。Canary Mail、Realtek Audio Control 和 Intel Graphics Software 等 Store 应用现在使用真实版本而不是 `Unknown` 进行检查。
- 自更新或由系统/厂商管理的 Windows 组件（Steam 内容、Office Click-to-Run、Visual Studio Installer/SDK 组件、Windows Update 组件、NVIDIA/Intel/Realtek 驱动和 HP 打印机软件）被归类为已管理，并显示在 **已是最新** 而不是 **无来源**。
- 没有自动来源的厂商应用（CryptoPro、Rostelecom/Госуслуги 插件）仍留在 **无来源**，并给出具体说明。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
