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
```

| 字段 | 必填 | 含义 |
| --- | --- | --- |
| `name` | 是 | 已安装应用的显示名称，与 `scan` 输出一致。按规范化名称匹配。 |
| `provider` | 是 | 来源标识：`winget` 或 `github`。其他来源（`wsl`、`brew`、`appstore`、`sparkle`）无需配置规则。 |
| `id` | 是 | 来源特定的标识：winget 包 id，或 GitHub 的 `owner/repo`。 |
| `pin` | 否 | 固定的版本。设置后该规则的更新会被跳过。 |
| `asset` | 否 | GitHub 发布包名称的子串，例如 `-setup.exe`。 |
| `silent_args` | 否 | 传给安装程序的静默安装参数；按 Windows 引号规则拆分。 |
| `sha256` | 否 | 下载文件的预期 SHA-256，十六进制或带 `sha256:` 前缀。 |
| `skip` | 否 | 要跳过的已提供版本，直到出现其他版本；按版本比较（`v1.0` 等于 `1.0`）。 |

规则由 `name` + `provider` 标识；保存相同的组合会替换原规则。带注释的示例配置见 [`configs/apps.example.toml`](../../configs/apps.example.toml)。

## 规则如何生效

- **`winget`**：带 `pin` 的规则会让该包 id 从 `check` 中隐藏；匹配时不区分大小写。不需要其他 winget 规则，因为该来源直接解析 `winget upgrade` 并对照扫描清单匹配行。
- **`github`**：只有当至少有一条 `provider = "github"` 的规则时才会运行。规则的 `name` 必须匹配已安装的应用；带 `pin` 的规则被跳过。发布版本与已安装版本比较，当版本更新或已安装版本未知时选择最新发布。
- **`brew`**：`brew outdated --json=v2 --greedy` 中固定的 formula 和 cask 会被跳过；cask 按紧凑名称与扫描到的 `.app` 包匹配。
- **任何来源**：`skip` 会隐藏列出的已提供版本，按规则名称或包 id 匹配；出现更新版本时会再次提供。`cpc skip <包>` 以及 GUI/TUI 的 Skip 操作会追加到该列表，`cpc unskip <包>` 会清空它。同步时两端的 skip 列表会取并集。

## 安装包选择与验证

对于 GitHub 发布，来源只保留当前平台的安装包（Windows 上 `.exe`/`.msi`；macOS 上 `.dmg`/`.pkg`/`.zip`）。如果设置了 `asset`，使用第一个匹配的包；否则选择 MSI（或首选的 macOS 归档）。SHA-256 来自规则中的 `sha256` 或 GitHub 发布的包摘要；只有匹配时才会运行安装程序。之后文件必须通过平台签名验证才能执行——见 [安全与信任](security.md)。

## `learn` 与合并

`cpc learn <名称> [owner/repo]` 写入一条 GitHub 规则。如果已存在同名同来源的规则，`learn` 会合并：未提供的 `--asset` 或 `--silent-args` 保留原值，`pin` 和 `sha256` 始终保留。不指定仓库参数时，`learn` 搜索 GitHub，只在匹配有把握且无歧义时才自动接受；否则列出候选并要求 `owner/repo`。见 [CLI 和 TUI](cli.md#learn)。
