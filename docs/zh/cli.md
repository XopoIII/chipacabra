# CLI 和 TUI

[English](../cli.md) · [Русский](../ru/cli.md) · 简体中文

`cpc` 二进制来自 `chipacabra-cli` crate。它是 `chipacabra-app`（基于 `chipacabra-core`）之上的轻量前端：扫描、检查、安装、清理、卸载、诊断和设置的行为在 CLI、TUI 和 GUI 中完全一致。

## 命令

```text
cpc [--profile <路径>] <命令>
```

`--profile` 是全局参数，默认为当前目录下的 `apps.toml`。配置文件不存在时视为空配置。

| 命令 | 作用 |
| --- | --- |
| `cpc` | 打印帮助。 |
| `cpc --version` | 打印版本。 |
| `cpc scan [--json]`（别名 `cpc apps`） | 列出已安装的应用。表格以制表符分隔：名称、版本、来源、详情。`--json` 输出完整清单 JSON。`--unmanaged` 只保留没有来源或配置规则可更新的应用。 |
| `cpc check [--json]` | 运行所有已配置的来源，打印可用更新和待清理残留。`--json` 输出快照（含无更新来源的应用和错误字符串）。写入 `last-check.json`。有可用更新时退出码为 10，有来源失败时为 1，否则为 0。 |
| `cpc show <包> [--json]` | 打印某个可用更新的发布详情和更新说明：版本、发布日期、链接和说明。`--json` 以 JSON 输出该更新。 |
| `cpc skip <包>` | 将当前提供的版本加入配置规则的 `skip` 列表，并在启用 Gist 同步时推送；出现更新版本时会再次提示。 |
| `cpc unskip <包>` | 清空 `id` 与该包匹配的规则的跳过列表。 |
| `cpc upgrade --id <包>` | 先运行 `check`，然后安装包 id 匹配的那个更新。 |
| `cpc upgrade --all` | 先运行 `check`，然后逐个安装所有可用更新。 |
| `cpc upgrade --auto` | 只安装匹配规则中 `auto = true` 的更新。 |
| `cpc self-update [--check] [--yes] [--json]` | 检查已签名发布清单中的新版 `cpc`（Windows、macOS 和 Linux），下载 CLI 归档，验证 SHA-256 和 Minisign 签名，并原子替换当前二进制文件。`--check` 只报告是否有更新并在有更新时以 10 退出；非交互安装需要 `--yes`；开发构建会被拒绝。 |
| `cpc auto [--mode notify\|auto]` | 定时运行入口：保存快照，然后通知可用更新（`notify`，默认），或安装允许的更新并通知结果（`auto`）。 |
| `cpc auth login [--token-stdin]` / `status` / `logout` | 使用 GitHub Device Flow 或从 stdin 读取个人令牌登录，查看账号和 API 配额，或删除已存储的令牌。 |
| `cpc doctor [--fix] [--json]` | 检查来源工具、GitHub 账号、缓存、最近快照和定时任务。`--fix` 应用安全的自动修复（缓存目录、默认通知计划、后续检查、macOS 的 `mas`）。有失败项时退出码为 1。 |
| `cpc leftovers [--json]` | 不运行来源检查，直接扫描并打印清理残留：名称、类型、风险、大小、原因和 id。`--json` 输出完整 JSON 数组。 |
| `cpc clean [--id <id>]... [--all] [--include-review] [--dry-run] [--yes] [--json]`（别名 `cleanup`） | 显示残留清理计划并在确认后把所选项目移入隔离区。未选择时只打印计划；`--all` 选择安全项目，`--include-review` 加入 review 风险项目；显式 `--id` 可在确认后选择任意项目，包括 risky 项。`--all` 永远不会选择 risky 项目（包含文档、数据库、密钥或可执行文件的孤立文件夹）。隔离失败会保留项目。非交互终端需要 `--yes`。 |
| `cpc maintenance [--provider <p>]... [--id <action>]... [--dry-run] [--yes] [--json]` | 预览并运行来源缓存清理操作（`brew.cleanup`、`npm.cache`、`storage.*`、`chipacabra.logs`、`linux.*`、`flatpak.unused`、WSL 缓存等）。未指定 `--provider` 时预览所有已知来源。 |
| `cpc uninstall <名称\|包\|键> [--leftover <id>]... [--dry-run] [--yes] [--json]` | 检查已安装软件，解析一个应用，显示卸载计划并在确认后删除。macOS 残留可通过 `--leftover` 选择；默认使用计划默认值。在 Linux 上，应用由所属发行版软件包、Flatpak 或 Snap 卸载，`~/.local` 下的用户级桌面条目会移入隔离区。 || `cpc quarantine [--json]` | 列出隔离区中的清理操作（id、时间、标签、项目数）。 |
| `cpc orphans [--json]` | 仅列出 `~/Library` 或 Windows `AppData` 下仅供复核的孤立应用数据及证据和大小；`--json` 输出 JSON 数组。 |
| `cpc storage [--path <dir>] [--limit N] [--files <MB>] [--json]` | 显示指定路径（默认为主目录）下最大的目录；使用 `--files` 时还会列出大于指定 MB 的文件；`--json` 以 JSON 输出相同数据。 |
| `cpc undo [op-id]` | 恢复最近（或指定）的隔离清理操作：放回文件并导入注册表导出。 |
| `cpc history [--json]` | 打印记录的安装/卸载/清理历史（最新的在最后）。 |
| `cpc schedule enable --at HH:MM [--mode notify\|auto]` | 安装当前用户的每日定时任务（macOS LaunchAgent、Windows 任务计划程序或 Linux systemd 用户定时器）。 |
| `cpc schedule disable` / `cpc schedule status` | 删除定时任务 / 查看是否已安装。 |
| `cpc tui` | 打开交互式终端界面，包含 Updates、System、Apps、Cleanup、Maintenance、Activity 和 Doctor 分区。 |
| `cpc sync [--remote <path>] [--gist] [--id <gist-id-or-url>] | 与同步文件夹或私有 GitHub Gist 进行三方合并（不带参数时使用设置中配置的 Gist）。 |
| `cpc learn <名称> [owner/repo]` | 在配置文件中添加或更新 GitHub 规则。不指定仓库时搜索 GitHub 并选择有把握的匹配。 |

### 选项

- `cpc learn` 会先检查已安装应用自带的 `app-update.yml`（若其中声明 `provider: github` 以及 `owner`/`repo`）；仓库仍会通过 GitHub API 验证，并且只有在当前平台有发布资源后才会保存规则。
- `cpc learn` 还接受 `--asset <子串>`（安装包名称过滤）和 `--silent-args <参数>`（静默安装参数）。显式 `--asset` 保存在当前 `os-arch` 键下的 `assets` 中，不影响其他平台。
- `cpc upgrade` 需要 `--id`、`--all` 或 `--auto` 之一，可组合使用。`--close-blockers` 会在安装失败时关闭属于该应用的进程并重试一次；在交互式终端中会先询问。不指定时只打印阻塞进程并给出提示。`--allow-publisher-change` 和 `--allow-weaker-evidence` 用于手动确认发布者身份或证据弱于上次已验证版本的安装；自动运行从不接受这些变化。
- `cpc check` 退出码：`0` 表示没有更新，`10` 表示有可用更新，`1` 表示至少一个来源失败（详情在标准错误）。
- `cpc schedule enable` 会把配置文件和可执行文件解析为绝对路径，并每天在指定本地时间运行 `<cpc> --profile <路径> auto --mode <模式>`。任务以当前用户身份运行，不需要管理员权限。`cpc auto` 使用与普通检查相同的 `GITHUB_TOKEN`/`GH_TOKEN` 环境变量。在 Linux 上，计划任务是 systemd 用户定时器（`chipacabra.timer`），需要可用的 `systemctl --user` 会话。
- 在 Linux 上，特权包管理器操作逐条通过 `sudo`（在终端完成交互式 `sudo -v` 授权后）或 `pkexec` 执行；chipacabra 本身从不以 root 运行，非交互运行需要已缓存的 sudo 凭据或 polkit。
- `cpc history` 输出以制表符分隔的行：Unix 时间戳、操作（`install`、`uninstall`、`cleanup`）、`ok`/`failed`、名称、详情。历史保存在 `<cache>/chipacabra/history.json`（最近 200 条）。
- `cpc clean`、`cpc maintenance` 和 `cpc uninstall` 将数据输出到标准输出，进度和警告输出到标准错误。`--dry-run` 只打印计划；非 TTY 环境下修改系统需要 `--yes`。三者都支持 `--json`。

## `check` 的输出

每个更新一行，以制表符分隔：

```text
7-Zip	24.09 -> 26.02	7zip.7zip	[winget]
ripgrep	14.1.0 -> 14.1.1	BurntSushi/ripgrep	[github]
curl	8.5.0-1 -> 8.5.0-2	curl	[wsl:Ubuntu]
```

- 来源列为 `[provider]`，WSL2 发行版内的软件包为 `[wsl:<distro>]`。Linux 主机软件包使用 `[linux]`、`[flatpak]` 或 `[snap]`。
- 同一次扫描发现的残留以 `leftover<TAB>名称<TAB>类型<TAB>详情` 打印，`类型` 为 `app`（孤立的卸载条目）、`shortcut`（损坏的 `.lnk`）、`wsl-config`/`wsl-orphan`（WSL 残留）、`linux-config`（已移除但遗留配置文件的 Linux 包）、`linux-orphan`（孤立的 Linux 依赖）、`autostart`（指向不存在程序的 LaunchAgent/Run 值）或 `orphan-data`（仅审查的 macOS 孤立应用数据）。
- 来源错误以 `error: ...` 输出到标准错误；某条规则失败不会隐藏其他规则发现的更新。只要有来源失败，`check` 就以非零状态退出。
- 没有可用更新时，`check` 打印 `everything is up to date`。

`upgrade` 对每个条目打印 `upgrading <名称> (<包>)`，然后打印 `done: <包>` 或 `failed: <名称> (<包>): <错误>`；创建了日志文件时打印 `log: <路径>`。

## TUI

`cpc tui` 通过 `chipacabra-app` 在工作线程中执行检查和修改操作，并通过共享通道报告进度。在宽终端下采用与桌面 GUI 一致的自适应三栏布局：左侧导航栏（实时计数）、中间工作区（工具栏与操作栏）以及右侧实时检查器（按 `I` 切换）。默认启用鼠标点击与滚轮滚动，可在设置中开关。点击覆盖侧栏、标签、行、复选框和操作按钮；滚轮可滚动列表、检查器和打开的弹窗列表；点击非破坏性弹窗外部可将其关闭。

主要分区：`Updates`、`System`、`Apps`、`Cleanup`（残留项 + 缓存维护）、`Activity`。`System` 显示操作系统更新（Windows Update 与驱动、macOS `softwareupdate`、Linux 发行版软件包与固件、Flatpak 运行时）；系统更新可以安装，但不能跳过或卸载；已安装/已暂存、仅等待重启的更新会标记为 `等待重启`，不可选中或重复安装。使用 `1`–`5` 或 `Tab` / `Shift+Tab` 切换；在任意位置均可打开 `Doctor`（`d`）、`Settings`（`s`）、`Quarantine / Undo`（`z`）、会话日志（`L`）和帮助（`?`）。

| 按键 | 动作 |
| --- | --- |
| `1`–`5`、`Tab`、`Shift+Tab` | 切换主要分区。 |
| `[`/`]` 或 `Left`/`Right` | 切换 Apps（`All`/`Up to date`/`WSL2` 或 Linux 上的 `System`/`No source`）和 Cleanup（`Leftovers`/`Source cleanup`）子标签。 |
| `Up`/`Down` 或 `k`/`j` | 移动光标。 |
| `J`/`K` | 滚动右侧检查器面板。 |
| `PageUp`/`PageDown`、`Home`/`G` | 跳转 10 行或首行/末行。 |
| `Space` / `a` | 切换当前行 / 全部可见可选项（Cleanup 中不选 risky 项）。 |
| `/` 或 `Ctrl+K` | 实时搜索过滤（`Enter` 应用，`Esc` 清除）。 |
| `p` / `g` | 切换来源过滤 / 切换平铺或按来源分组（Updates 和 System）。 |
| `u` | Updates / System：安装选中或当前更新。Cleanup：清理残留 / 运行维护。绝不执行卸载。 |
| `i` | Updates：跳过或恢复当前更新（System 更新不可跳过）。 |
| `x` | Updates / Apps：通过交互式卸载预览弹窗卸载所选或当前应用（macOS 支持勾选残留项）。 |
| `n` / `Enter` | 查看详情 / 发布说明 / 折叠分组 / 为无来源应用查找更新来源。 |
| `o` / `e` / `y` | 在浏览器打开链接 / 在文件管理器显示路径 / 复制 CLI 升级命令（OSC 52）。 |
| `r` / `R` | 刷新当前分区 / 重试失败的更新。 |
| `d` / `s` / `z` | 打开环境诊断（`f` 自动修复）、设置（检查更新、主题、图标颜色、语言、鼠标、GitHub、Gist 同步、计划任务）或隔离区撤销选择器。 |
| `U` | 打开 cpc 自更新弹窗（启动时自动检查，有新版本时显示横幅和侧栏操作）。 |
| `I` / `L` / `?` | 切换检查器 / 会话日志 / 快捷键帮助。 |
| `Esc` / `c` | 清除过滤、关闭弹窗、取消运行中的操作，或关闭阻塞进程并重试。 |
| `q` / `Ctrl-C` | 退出；等待当前操作结束。 |

设置（`s`）支持切换 `Terminal (ANSI)`（默认）、`One Dark` 和 `One Light` 主题，选择像素吉祥物**图标颜色**（`自动（单色）`、`薄荷绿`、`珊瑚橙`、`电光蓝`——在侧栏以及 `cpc` / `cpc doctor` 横幅中以 Unicode 半块像素绘制，并与桌面 GUI 共享），选择界面语言（`System`、`English`、`Русский`、`简体中文`），开关鼠标支持，登录 GitHub（OAuth Device Flow 或 PAT），管理私有 Gist 配置同步、启用或禁用每日计划任务，以及检查 `cpc` 更新。自更新弹窗（`U` 或设置中的“检查更新”）验证已签名发布清单，带进度下载归档并安装新的 `cpc` 二进制文件；重启 `cpc` 后使用新版本。TUI 启动时也会检查一次更新，有新版本时显示非阻塞横幅。

每个修改操作都会把操作日志写入 `<cache>/chipacabra/logs/operations-<时间戳>-<pid>.log`，每行带经过秒数前缀；退出时 TUI 会打印日志路径。

## 本地状态和后台运行

- `<cache>/chipacabra/last-check.json` —— 最近一次检查的快照（更新、残留、错误字符串、无来源应用）。由 `check`、`upgrade`、`auto`、TUI 和 GUI 写入。
- `<cache>/chipacabra/trust.json` —— 直接下载更新的有界发布者/证据基线（签名者标识、证据标志、已验证版本）。
- `<cache>/chipacabra/history.json` —— 有上限的操作历史，供 `cpc history` 读取，GUI 启动时加载到 Activity 列表。
- `<cache>/chipacabra/logs/` —— 每次运行的操作日志。
- `<cache>/chipacabra/quarantine/<op-id>/` —— 清理/卸载移除的文件、删除注册表值的 `.reg` 导出和 `manifest.json`。超过 7 天或总共超过 512 MB 的条目会自动清理。`cpc undo` 恢复最近一次（或按 id）操作；`cpc leftovers` 显示每个条目的检测原因、大致大小和风险（`safe`、`review`、`risky`）。
- 定时运行：`cpc schedule enable --at 03:30 --mode notify`（默认）只检查并在有更新时发送系统通知。`--mode auto` 还会安装配置规则中 `auto = true` 的更新，正常验证签名/SHA；失败项记录到历史和日志，其余继续。在 Linux 上任务是 systemd 用户定时器，通知在可用时通过 `notify-send` 发送。

## GitHub 认证

`cpc auth login` 通过内置的 chipacabra OAuth 应用启动 GitHub Device Flow（开发时可用
`CHIPACABRA_GITHUB_CLIENT_ID` 覆盖公开 client id），打印一次性代码、打开浏览器并等待确认。
`printf %s "$TOKEN" | cpc auth login --token-stdin` 改为验证 personal access
token。令牌保存在 macOS Keychain 或 Windows 凭据管理器中；其他系统（包括 Linux）保存到权限为 `0600` 的 `<cache>/chipacabra/github-token`。
`GITHUB_TOKEN` 和 `GH_TOKEN` 仍可作为环境变量后备。令牌用于搜索、发布和后续 Gist
同步，绝不会写入 `apps.toml`、日志或诊断。`cpc auth status` 显示登录名、令牌来源和
API 剩余配额和重置时间；`cpc auth logout` 删除已存储的令牌。Device Flow 的 OAuth App 注册见[开发文档](development.md#github-oauth-app)。

## `learn`

`cpc learn "Krita"` 在 GitHub 上搜索（`in:name,description`，按星标数优先）。对于 `AmneziaVPN` 这类驼峰名称，还会尝试拆分单词的查询和仅名称查询；评分考虑规范化名称、驼峰分词、仓库所有者与发布者的匹配、可执行文件元数据和描述。只有分数至少为 55 且领先第二名至少 20 时才自动选择匹配；否则列出最多五个候选（含星标、语言、描述和最后推送日期），并要求提供 GitHub 链接或 `owner/repo`。

`cpc learn "Krita" KDE/krita --asset=-setup.exe` 和 `cpc learn "AmneziaVPN" https://github.com/amnezia-vpn/amnezia-client/` 会直接写入规则；支持末尾斜杠、`.git`、发布页面链接和 `github.com/...` 链接。对已有规则执行 learn 时会合并：未提供的 `--asset` 或 `--silent-args` 保留旧值，而 `pin` 和 `sha256` 始终保留。`--asset` 会按当前平台写入 `assets`。配置文件保存到 `--profile` 指定的路径（默认 `apps.toml`）。

## 缓存和日志

- Windows：`%LOCALAPPDATA%\chipacabra\`
- macOS：`~/Library/Caches/chipacabra/`
- Linux：`$XDG_CACHE_HOME/chipacabra/` 或 `~/.cache/chipacabra/`

其中：`logs/` 存放操作日志，`github/` 存放带 ETag 缓存的 GitHub API 响应，`appstore/` 存放 iTunes 查询响应，`sparkle/` 存放缓存的 appcast。缓存未命中或写入失败只会多发一次请求。

## 示例

```sh
cpc scan --json | jq '.[] | select(.name | test("krita"; "i"))'
cpc check
cpc upgrade --id KDE/krita
cpc --profile ~/dotfiles/apps.toml tui
```
