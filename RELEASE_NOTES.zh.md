# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文

## chipacabra v0.18.0

Linux 支持版本。

### 亮点

- Linux 主机支持：XDG 桌面条目扫描器、Flatpak 和 Snap 清单、在单独的 **系统软件包**
  分类中显示 `apt`、`dnf`、`pacman` 和 `zypper` 系统包、语言生态以及强制
  SHA-256 校验的 GitHub Releases。
- Linux 来源通过发行版管理器安装 `.deb`/`.rpm`，AppImage、归档、`.sh` 安装程序和
  二进制文件安装到 `~/.local`。chipacabra 从不以 root 运行：特权命令通过 `sudo`
  （终端授权后）或 `pkexec` 执行。
- Linux 残留清理、缓存维护操作、`cpc doctor` 检查、用于 `cpc schedule` 的 systemd
  用户定时器、TUI 的 **系统** 标签页和桌面 GUI。
- GitHub Releases 现在发布 Linux x64 CLI、GUI 归档和 `.deb`，`scripts/install.sh`
  也支持 Linux。

### 重要

- Linux 没有针对下载的 GitHub 资源的平台签名校验，因此需要匹配的 SHA-256；发行版
  软件包依赖其仓库签名。
- macOS 应用只有 ad-hoc 签名，Windows 安装程序未代码签名或公证，因此 Gatekeeper 和
  SmartScreen 可能会警告。安装程序不会自动更新任何内容。
