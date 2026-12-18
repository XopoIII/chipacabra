# CLI 和 TUI

[English](../cli.md) · [Русский](../ru/cli.md) · 简体中文

`cpc` 二进制来自 `chipacabra-cli` crate。它是 `chipacabra-core` 之上的轻量前端：扫描、检查和安装的行为与 TUI 和 GUI 完全一致。

## 命令

```text
cpc [--profile <路径>] <命令>
```

`--profile` 是全局参数，默认为当前目录下的 `apps.toml`。配置文件不存在时视为空配置。

| 命令 | 作用 |
| --- | --- |
| `cpc` | 打印帮助。 |
| `cpc --version` | 打印版本。 |
| `cpc scan [--json]` | 列出已安装的应用。表格以制表符分隔：名称、版本、来源、详情。`--json` 输出完整清单 JSON。`--unmanaged` 只保留没有来源或配置规则可更新的应用。 |
| `cpc check` | 运行所有已配置的来源，打印可用更新和待清理残留。有来源失败时以非零状态退出。 |
| `cpc show <包> [--json]` | 打印某个可用更新的发布详情和更新说明：版本、发布日期、链接和说明。`--json` 以 JSON 输出该更新。 |
| `cpc skip <包>` | 将当前提供的版本加入配置规则的 `skip` 列表；出现更新版本时会再次提示。 |
| `cpc unskip <包>` | 清空 `id` 与该包匹配的规则的跳过列表。 |
| `cpc upgrade --id <包>` | 先运行 `check`，然后安装包 id 匹配的那个更新。 |
| `cpc upgrade --all` | 先运行 `check`，然后逐个安装所有可用更新。 |
| `cpc tui` | 打开交互式终端界面。 |
| `cpc learn <名称> [owner/repo]` | 在配置文件中添加或更新 GitHub 规则。不指定仓库时搜索 GitHub 并选择有把握的匹配。 |

### 选项

- `cpc learn` 还接受 `--asset <子串>`（安装包名称过滤）和 `--silent-args <参数>`（静默安装参数）。
- `cpc upgrade` 需要 `--id` 或 `--all`。`--close-blockers` 会在安装失败时关闭属于该应用的进程并重试一次；在交互式终端中会先询问。不指定时只打印阻塞进程并给出提示。

## `check` 的输出

每个更新一行，以制表符分隔：

```text
7-Zip	24.09 -> 26.02	7zip.7zip	[winget]
ripgrep	14.1.0 -> 14.1.1	BurntSushi/ripgrep	[github]
curl	8.5.0-1 -> 8.5.0-2	curl	[wsl:Ubuntu]
```

- 来源列为 `[provider]`，WSL2 发行版内的软件包为 `[wsl:<distro>]`。
- 同一次扫描发现的残留以 `leftover<TAB>名称<TAB>类型<TAB>详情` 打印，`类型` 为 `app`（孤立的卸载条目）或 `shortcut`（损坏的 `.lnk`）。
- 来源错误以 `error: ...` 输出到标准错误；某条规则失败不会隐藏其他规则发现的更新。只要有来源失败，`check` 就以非零状态退出。
- 没有可用更新时，`check` 打印 `everything is up to date`。

`upgrade` 对每个条目打印 `upgrading <名称> (<包>)`，然后打印 `done: <包>` 或 `failed: <名称> (<包>): <错误>`；创建了日志文件时打印 `log: <路径>`。

## TUI

`cpc tui` 在工作线程中执行检查和安装，并通过通道报告进度。事件循环每 100 毫秒轮询按键。

| 按键 | 动作 |
| --- | --- |
| `Up`/`Down` 或 `k`/`j` | 移动光标。 |
| `PageUp`/`PageDown` | 移动 10 行。 |
| `Home`/`End` 或 `g`/`G` | 跳到第一行/最后一行。 |
| `Space` | 切换当前行的选择状态。 |
| `a` | 切换所有可见行的选择状态。 |
| `/` | 开始编辑过滤条件；`Enter` 应用，`Esc` 清除。 |
| `Esc`（非编辑时） | 清除过滤条件。 |
| `r` | 重新检查。 |
| `n` | 打开当前更新的发布说明（`j`/`k` 或 `PageUp`/`PageDown` 滚动，`Esc` 关闭）。 |
| `c` | 安装失败且被运行中的进程阻塞时：关闭这些进程并重试安装选中的更新。 |
| `l` | 打开没有更新来源的已安装应用列表；`Enter` 为当前应用搜索 GitHub 仓库并添加规则（`cpc learn`），`Esc` 关闭。 |
| `u` 或 `Enter` | 安装选中的更新。 |
| `q` | 退出；会等待正在进行的安装结束。 |
| `Ctrl-C` | 退出。 |

底部显示当前进度和状态。每次安装会话都会把操作日志写入 `<cache>/chipacabra/logs/operations-<时间戳>-<pid>.log`，每行带经过秒数前缀；退出时 TUI 会打印日志路径。

## `learn`

`cpc learn "Krita"` 在 GitHub 上搜索（`in:name,description`，按星标数优先），按规范化名称、可执行文件元数据、发布者和描述打分，只有分数至少为 55 且领先第二名至少 20 时才自动选择匹配。否则列出最多五个候选并要求提供 `owner/repo`。

`cpc learn "Krita" KDE/krita --asset=-setup.exe` 直接写入规则。对已有规则执行 learn 时会合并：未提供的 `--asset` 或 `--silent-args` 保留旧值，而 `pin` 和 `sha256` 始终保留。配置文件保存到 `--profile` 指定的路径（默认 `apps.toml`）。

## 缓存和日志

- Windows：`%LOCALAPPDATA%\chipacabra\`
- macOS：`~/Library/Caches/chipacabra/`

其中：`logs/` 存放操作日志，`github/` 存放带 ETag 缓存的 GitHub API 响应，`appstore/` 存放 iTunes 查询响应，`sparkle/` 存放缓存的 appcast。缓存未命中或写入失败只会多发一次请求。

## 示例

```sh
cpc scan --json | jq '.[] | select(.name | test("krita"; "i"))'
cpc check
cpc upgrade --id KDE/krita
cpc --profile ~/dotfiles/apps.toml tui
```
