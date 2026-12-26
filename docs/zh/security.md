# 安全与信任

[English](../security.md) · [Русский](../ru/security.md) · 简体中文

chipacabra 会运行安装程序，因此其能力等同于下载器。它的核心承诺是：任何下载的安装程序在执行前都必须经过验证，无法验证的内容会被拒绝并说明原因。仓库中的 [`SECURITY.md`](../../SECURITY.md) 是简明策略；本页说明如何落实它。

## 安装程序验证

1. **SHA-256** —— 当校验和已知时（配置文件的 `sha256` 字段或 GitHub 为发布包提供的摘要），下载的字节必须匹配。接受 `sha256:` 前缀。
2. **平台签名** —— 在哈希检查之后：
   - **Windows**：通过 `WinVerifyTrust` 验证 Authenticode，使用离线缓存的信任状态且不显示 UI。未签名、无效或不受信任的文件会被拒绝。
   - **macOS `.pkg`**：`pkgutil --check-signature` 和 `spctl --assess --type install`。
   - **macOS 包和可执行文件**：`codesign --verify --deep --strict` 和 `spctl --assess --type execute`。两者都需要，因为单独 `codesign` 会接受 ad-hoc 和自签名。
   - **Sparkle**：安装前使用应用的 `SUPublicEDKey` 验证下载归档的 EdDSA 签名。
   - **Linux GitHub 资源**：Linux 主机和 WSL 发行版都要求校验和（规则中的 `sha256` 或 GitHub 资源摘要）；普通 Linux 发行版没有平台签名校验，因此校验和是信任基础。发行版软件包依赖其仓库签名。
3. **拒绝** —— 无法验证的下载会被删除且不会运行。在没有签名校验的平台上（Linux 主机），会拒绝直接运行安装程序，只运行带强制校验和的 Linux 资源安装器。

### 发布者连续性

验证还会提取稳定的发布者标识：macOS 使用代码签名的 `TeamIdentifier`（`.pkg` 使用 `Developer ID Installer` 团队），Windows 使用规范化后的证书主题。安装更新前，chipacabra 会将其与当前已安装应用的签名者以及本地信任账本 `<cache>/chipacabra/trust.json` 比较。发布者不同会被拒绝；如果加密证据（SHA-256、平台签名或 Sparkle EdDSA）弱于上次已验证版本，账本也会拒绝。同一发布者主题的证书续期会被接受并记录新的指纹。

这些连续性检查适用于 chipacabra 自己下载的安装程序（GitHub Releases、Roblox、Sparkle；仅校验哈希的 WSL 安装不做发布者检查）。手动 `cpc upgrade` 可以用 `--allow-publisher-change` 或 `--allow-weaker-evidence` 确认有意的变更；自动运行从不接受这些覆盖。账本原子写入（支持时权限为 `0600`），不包含机密。

CLI 更新清单（`chipacabra-release.json`）使用内置 Minisign 公钥对清单原始字节进行验证；只接受项目 GitHub Releases 前缀下的发布下载 URL，所选归档必须在解压和 `--version` 冒烟测试前匹配已签名的 SHA-256 和大小。清单覆盖 Windows、macOS 和 Linux 的 `cpc` 二进制，以及 Linux 桌面应用的归档。Windows 和 macOS 的桌面应用通过 Tauri updater 插件使用同一个签名密钥，并验证每个更新产物的签名；Linux 桌面应用和 `cpc` 更新使用已签名清单与 SHA-256 校验。

操作系统更新由平台自身的更新机制执行，而不是由 chipacabra 下载：Windows 更新和驱动使用 Windows Update Agent，macOS 使用 `softwareupdate`，Linux 发行版软件包使用 `apt`/`dnf`/`pacman`/`zypper` 仓库，固件使用 `fwupd`。对这些包的信任来自操作系统的签名策略。chipacabra 只协调提权，从不以 root 运行。

下载的安装程序位于唯一的临时目录中，无论验证或安装成功还是失败都会在结束后删除。macOS `.zip`/`.dmg` 安装会保留旧包直到新副本成功替换，失败时恢复旧包。

## 卸载安全

- 只有严格位于已知安装根目录（`Program Files`、`LocalAppData\Programs`、`/Applications`）内的安装目录才会被删除；根目录本身和其他路径永远不会被删除。
- 不在这些规则内的残留会报告在 `kept_paths` 中而不是被删除。
- 临时文件和快捷方式清理匹配由应用名称派生的名称；前缀匹配至少需要四个字符。
- 卸载程序失败时会在任何清理之前停止。
- 在 Linux 上，应用通过所属包管理器、Flatpak 或 Snap 卸载；`~/.local` 下的用户级桌面条目和二进制文件会移入隔离区。特权命令逐条通过 `sudo` 或 `pkexec` 执行。
- 残留和卸载清理会把项目移入隔离区；如果无法隔离，或注册表键无法导出以便撤销，项目会保留并报告，而不会永久删除。
- 包含用户文档、数据库、密钥或嵌套可执行文件的孤立应用数据文件夹标记为 `risky`；批量清理不会选择它们，必须对具体项目显式确认。符号链接和重解析点不会作为孤立文件夹扫描或删除，删除前会重新评估风险。
## 配置文件是可执行输入

`apps.toml` 是本机状态并被 git 忽略。从别人仓库拿到的配置文件可以指向任意 GitHub 仓库、安装包、静默参数和哈希，因此请像对待代码一样对待它：使用前先审阅。配置文件从不包含凭据。

## 秘密与网络

- GitHub 凭据通过 `cpc auth login` / GUI 设置面板保存在 macOS Keychain 或 Windows 凭据管理器中；在 Linux 上写入权限为 `0600` 的 `<cache>/chipacabra/github-token`。`GITHUB_TOKEN` 和 `GH_TOKEN` 仍作为环境变量后备。令牌绝不会写入 `apps.toml`、日志、诊断或同步文件。
- OAuth Device Flow 请求 `gist read:user` scope，使同一次登录可以通过私有 Gist 同步配置并读取账号登录名。也可以改用 PAT（Gist 同步需要 `gist` scope）。
- 所有 GitHub API 请求都经过同一个客户端，令牌只发送给 GitHub，认证和限流错误不会回显密钥。
- HTTP 响应缓存在 `<cache>/chipacabra/` 中用于 ETag 重新验证；缓存未命中或写入失败只会多发一次请求。
- 来源命令带超时运行；在 Linux 上唯一的交互步骤是 `sudo -v` 授权提示。不收集遥测，也不会上传任何内容。如果在 `[policy]` 中显式启用 `security_advisories = true`，过时生态包（`npm`、`cargo`、`pip`/`pipx`、`gem`、`go`，包括 WSL 内）的精确包名和版本会发送到 `https://api.osv.dev/v1/querybatch`；结果在本地缓存 24 小时，该选项默认关闭。OSV 查询失败只会成为警告，绝不会隐藏更新。

## 报告漏洞

请通过 GitHub Security Advisories 私下报告：
<https://github.com/Xopoiii/chipacabra/security/advisories/new>。不要为漏洞公开 issue。目前还没有受支持的发布版本；项目是个人优先且处于 1.0 之前。
