# FAQ

[English](../faq.md) · [Русский](../ru/faq.md) · 简体中文

## 支持哪些平台？

Windows（包括 WSL2 发行版内的软件包）、macOS 和 Linux（XDG 桌面条目、Flatpak、Snap、`apt`/`dnf`/`pacman`/`zypper` 发行版软件包、GitHub 发布和语言生态）。

## 为什么是“个人优先”？

它是为一台 Windows PC 和一台 MacBook 打造的。不承诺支持，也不承诺路线图。`apps.toml` 配置文件描述个人机器，永远不会进入仓库。

## 有签名的发布版本或安装程序吗？

还没有。GitHub Releases 会附上预编译的 CLI `cpc` 归档和桌面 GUI 安装包（macOS 的
`chipacabra.app` 和 Windows 的当前用户 NSIS 安装程序），以及 `SHA256SUMS` 和 GitHub
构建来源证明。它们尚未代码签名或公证；macOS 应用只有 ad-hoc 签名，因此 SmartScreen
和 Gatekeeper 可能会警告。请使用快速开始脚本安装，或从源码构建。

## 为什么 `cargo install chipacabra-cli` 安装的是旧版本？

crates.io 上的 crate 可能落后于仓库，尤其是打标签发布期间。要使用当前代码，请在检出目录中执行 `cargo install --path crates/chipacabra-cli`，或运行 `cargo build --release`。

## 需要为每个应用写规则吗？

不需要。`winget`、`wsl`、`brew`、`appstore`、`sparkle` 以及语言生态（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）会自行发现更新，包括 WSL2 发行版内的包。规则只用于 GitHub Releases 映射（主机或带 `distro` 的 WSL 规则）以及固定版本/静默参数。使用 `cpc learn` 创建 GitHub 规则。

## 安装程序如何验证？

在已知校验和时检查 SHA-256，然后在 Windows 上验证 Authenticode，在 macOS 上验证 codesign + Gatekeeper，Sparkle 更新还会验证 EdDSA 签名。无法验证的文件会被删除并拒绝。详情见 [安全与信任](security.md)。

## 运行 `learn` 时配置文件会怎样？

`learn` 会合并到同名同来源的现有 GitHub 规则：未提供的 `--asset` 或 `--silent-args` 保留原值，而 `pin` 和 `sha256` 始终保留。

## WSL 软件包如何卸载？

WSL 软件包属于 Linux 发行版，通过其包管理器（`apt`、`dnf`、`pacman`、`zypper`）以 root 身份或通过生态工具（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）以默认用户身份卸载。GUI 会显示将在发行版内运行的命令。只列出和更新全局包；项目仓库及本地依赖不会被改动。通过 GitHub 安装的 WSL 包需手动管理。

## 什么是 Leftovers？

文件已消失的孤立 Windows 卸载条目，以及开始菜单或桌面上损坏的 `.lnk` 快捷方式。它们不会出现在更新中，可以在 GUI 的 Leftovers 区域清理，或通过 `cpc check` 的输出看到。

## 更新包括驱动程序吗？

在 Windows 上，`drivers` 来源会通过 Windows Update Agent 查询 Microsoft Update 提供的驱动更新，与已安装的驱动版本比较，并通过一次提权提示安装选中的更新。卸载驱动行会用 `pnputil` 移除绑定的第三方驱动包，或在没有已安装包时隐藏 Windows Update 中的提议；移除驱动可能导致设备在 Windows 重新安装驱动前无法工作。

## 什么是 macOS 卸载预览？

在移除 macOS 应用前，chipacabra 会列出发现的残留（缓存、偏好设置、容器、launch agents/daemons、收据、临时文件、隐私权限等）及其大小和风险标记。只删除选中的项目，涉及系统文件夹时只请求一次管理员权限。
