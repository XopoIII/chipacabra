# 配置文件 (`apps.toml`)

[English](../profile.md) · [Русский](../ru/profile.md) · 简体中文

配置文件是本机状态：它列出应用的显式规则，永远不会提交到仓库。它位于当前目录的 `apps.toml`，或 `--profile` 指定的路径。GUI 会优先读取本地 `apps.toml`，否则在 macOS 上读取 `~/Library/Application Support/dev.chipacabra.gui/apps.toml`。

从别人仓库拿到的配置文件是可执行输入：请像对待代码一样对待它。

## 结构

```toml
[[apps]]
name = "7-Zip"
provider = "winget"
id = "7zip.7zip"

[[apps]]
name = "ripgrep"
provider = "github"
id = "BurntSushi/ripgrep"
asset = "-x86_64-pc-windows-msvc.zip"
silent_args = "/S"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

[[apps]]
name = "Krita"
provider = "winget"
id = "KDE.Krita"
skip = ["6.0.0"]
auto = true

[[apps]]
name = "gopls"
provider = "github"
id = "golang/tools"
distro = "Ubuntu"
asset = "linux-amd64.tar.gz"
silent_args = "/usr/local"
sha256 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
```

| 字段 | 必填 | 含义 |
| --- | --- | --- |
| `name` | 是 | 已安装应用的显示名称，与 `scan` 输出一致（或 WSL 发行版内的包名）。按规范化名称匹配。 |
| `provider` | 是 | 来源标识：`winget`、`msstore` 或 `github`。其他来源（`wsl`、`linux`、`flatpak`、`snap`、`brew`、`appstore`、`sparkle`）和语言生态（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）无需配置规则。 |
| `id` | 是 | 来源特定的标识：winget 包 id、Microsoft Store 产品 id，或 GitHub 的 `owner/repo`。 |
| `pin` | 否 | 固定的版本。设置后该规则的更新会被跳过。 |
| `asset` | 否 | GitHub 发布包名称的子串，例如 `-setup.exe`。 |
| `assets` | 否 | 按平台覆盖的映射，例如 `assets = { "macos-aarch64" = "macos-arm64", "windows-x86_64" = "win-x64.exe" }`。查找顺序为 `os-arch`、`os`，最后是旧的 `asset`。 |
| `silent_args` | 否 | 传给安装程序的静默安装参数；按 Windows 引号规则拆分。对于 WSL 归档，这是解压目录（默认 `/usr/local`）；在 Linux 主机上归档解压到 `silent_args` 或 `~/.local/opt/<名称>`；对于 `.sh` 资源，这是脚本参数。 |
| `sha256` | 否 | 下载文件的预期 SHA-256，十六进制或带 `sha256:` 前缀。除非 GitHub 发布资源摘要，否则 Linux 主机和 WSL 安装都必须提供。 |
| `skip` | 否 | 要跳过的已提供版本，直到出现其他版本；按版本比较（`v1.0` 等于 `1.0`）。 |
| `auto` | 否 | `true` 允许无人值守运行（`cpc upgrade --auto`、`cpc auto --mode auto`）安装该规则的更新。默认 `false`。 |
| `distro` | 否 | GitHub Releases 规则针对的 WSL 发行版；省略时表示主机（Windows、macOS 或 Linux）。 |

规则由 `name` + `provider` + `distro` 标识；保存相同的组合会替换原规则。同步时 `skip` 列表取并集，`auto` 按普通字段合并（单侧修改会保留）。带注释的示例配置见 [`configs/apps.example.toml`](../../configs/apps.example.toml)。

## 自动更新策略

可选的顶层 `[policy]` 仅控制 `auto = true` 的无人值守安装；手动 `cpc upgrade --all`/`--id` 和 GUI 选择不受限制。

```toml
[policy]
auto_cooldown_days = 7         # 省略或 0 表示关闭
auto_major_upgrades = false    # 省略保持旧行为（允许自动 major 升级）
security_advisories = true     # 可选启用 OSV 公告查询
```

- `auto_cooldown_days`：当发布日期已知时（GitHub Releases、winget、Microsoft Store、Mac App Store、Windows 驱动和 Sparkle），自动运行会跳过早于该天数的新版本。修复已知公告且未引入新公告的安全更新，以及 Sparkle 重要更新，可绕过冷却期。
- `auto_major_upgrades = false`：不会自动安装新的 major 版本（仍可手动安装）；版本未知时保持旧行为。
- Sparkle appcast 还会为自动运行提供 `minimumAutoupdateVersion` 和分阶段发布延迟；重要更新只绕过冷却/分阶段限制。
- 缺少发布日期时按旧行为允许，而不是安全保证。

## 规则如何生效

- **`winget`**：带 `pin` 的规则会让该包 id 从 `check` 中隐藏；匹配时不区分大小写。发现的更新来自 `winget upgrade`；显式规则还会通过 `winget show` 检查包 id，从而映射未在该表中列出的已安装应用。
- **`msstore`**：显式规则会把已安装应用映射到 Microsoft Store 产品 id；最新兼容包版本来自公开的 Microsoft Store 显示目录（失败时回退到 `winget show --source msstore`），并通过 `winget install --source msstore` 安装更新。
- **`github`**：只有当至少有一条 `provider = "github"` 的规则时才会运行。规则的 `name` 必须匹配已安装的应用；带 `pin` 的规则被跳过。发布版本与已安装版本比较，当版本更新或已安装版本未知时选择最新发布。没有 `distro` 的规则针对主机；带有 `distro = "<名称>"` 的规则针对该 WSL 发行版内已安装的生态包。
- **`brew`**：`brew outdated --json=v2 --greedy` 中固定的 formula 和 cask 会被跳过；cask 按紧凑名称与扫描到的 `.app` 包匹配。
- **任何来源**：`skip` 会隐藏列出的已提供版本，按规则名称或包 id 匹配；出现更新版本时会再次提供。`cpc skip <包>` 以及 GUI/TUI 的 Skip 操作会追加到该列表，`cpc unskip <包>` 会清空它。同步时两端的 skip 列表会取并集。
- **无人值守运行**：`auto = true` 表示该规则可在 `cpc upgrade --auto` 和 `cpc auto --mode auto` 中无需询问地安装。任何来源都适用（对自动发现的来源，添加匹配 `name` 或 `id` 的规则）；没有 `auto` 的规则永远不会自动安装；仍会执行正常的签名验证和 skip 规则。

## 安装包选择与验证

对于 GitHub 发布，来源只保留当前平台的安装包（Windows 上 `.exe`/`.msi`；macOS 上 `.dmg`/`.pkg`/`.zip`；Linux 上为 Linux 软件包和归档）。如果 `assets` 中有当前 `os-arch` 或 `os` 的条目，就用它的子串选择安装包；否则使用旧的 `asset`。没有模式时优先当前 CPU 架构（`arm64`/`aarch64` 或 `x64`/`x86_64`，接受 universal 构建），然后按通常的 MSI、macOS 归档或 Linux 软件包顺序选择。因此同步的规则可以同时包含 Windows、macOS 和 Linux 的安装包。对于带有 `distro` 的规则，除非显式 `asset`/`assets` 模式匹配其他文件，否则使用 Linux 包和归档（`.deb`、`.rpm`、`.tar.gz`/`.tgz`/`.tar.xz`、`.zip`、`.AppImage`、`.sh`）。Linux 主机和 WSL 安装都必须提供 SHA-256（规则的 `sha256` 或 GitHub 资源摘要）。在 Linux 主机上，`.deb`/`.rpm` 包通过发行版管理器以管理员权限安装，AppImage、归档、`.sh` 安装程序和二进制文件安装到 `~/.local`；在 WSL 内资源以 root 身份安装，详见 [WSL2 更新](wsl.md)。普通 Linux 发行版没有平台签名校验，因此校验和是信任基础。SHA-256 来自规则中的 `sha256` 或 GitHub 发布的包摘要；只有匹配时才会运行安装程序。在 Windows 和 macOS 上文件之后还必须通过平台签名验证才能执行；在 Linux 上强制 SHA-256 就是信任基础——见 [安全与信任](security.md)。

## 多机同步

`cpc sync --remote <路径>` 将本地配置与同步文件夹中的副本合并（iCloud Drive、OneDrive、Dropbox、Syncthing 或 git checkout）。`cpc sync --gist`（或 `--id <id或URL>`）改用私有 GitHub Gist：首次运行会查找包含 `chipacabra-apps.toml` 文件且描述为 `chipacabra profile` 的现有 Gist，没有则创建。GUI 设置面板可以启用、关联、立即同步或断开同一个 Gist；启用同步后，GUI/CLI/TUI 会在检查前拉取，并在 `learn` 后推送。需要令牌具有 `gist` scope。

## `learn` 与合并

`cpc learn <名称> [owner/repo]` 写入一条 GitHub 规则。如果已存在同名同来源的规则，`learn` 会合并：未提供的 `--asset` 或 `--silent-args` 保留原值，`pin` 和 `sha256` 始终保留。显式 `--asset`（或 GUI 安装包选择器）保存在当前 `os-arch` 键下的 `assets` 中，不影响其他平台；自动选择不会固定安装包。不指定仓库参数时，`learn` 搜索 GitHub，只在匹配有把握且无歧义时才自动接受；否则列出候选并要求 `owner/repo`。见 [CLI 和 TUI](cli.md#learn)。
