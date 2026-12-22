# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.16.0

面向 Windows 和 macOS 的 CLI 预编译发布与一键安装。

### 主要更新

- GitHub Releases 现在发布适用于 Windows x64、macOS Apple Silicon 和 macOS Intel 的 `cpc` 归档，由 `.github/workflows/release.yml` 构建。该 workflow 会检查标签是否与 workspace 版本一致，对原生二进制做冒烟测试，生成 `SHA256SUMS`，并附上 GitHub 构建来源证明。
- 用一条命令即可安装最新 CLI：macOS 上运行 `curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh`，Windows 的 PowerShell 中运行 `irm https://github.com/Xopoiii/chipacabra/releases/latest/download/install.ps1 | iex`。两个脚本都会用 `SHA256SUMS` 校验归档，把 `cpc` 安装到用户目录，并打印后续步骤。
- README、FAQ 和开发指南已用英语、俄语和中文说明下载、校验和验证、attestation 检查及发布流程。

### 重要

- 二进制文件和安装脚本尚未代码签名或公证，因此 SmartScreen 和 Gatekeeper 可能会警告。暂不包含 GUI 安装程序。
