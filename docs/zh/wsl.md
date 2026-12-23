# WSL2 更新

[English](../wsl.md) · [Русский](../ru/wsl.md) · 简体中文

在 Windows 上，`wsl` 来源检查每个已注册 WSL2 发行版内的软件包。系统软件包和语言生态无需配置规则：发行版、包管理器和生态工具会自动发现。带有 `distro = "<名称>"` 的 GitHub Releases 规则可以明确指定一个发行版。在 Linux 主机上，相同的 `apt`/`dnf`/`pacman`/`zypper` 支持通过 `linux` 来源在本地运行；参见 [扫描、更新来源与验证](providers.md#linux-清单)。

## 发现

- 从当前用户的注册表键 `Software\Microsoft\Windows\CurrentVersion\Lxss` 读取 WSL2 发行版；只包含 `Version = 2` 的条目，按名称排序。
- 在每个发行版内运行探测，对 `apt-get`、`dnf`、`pacman` 和 `zypper` 执行 `command -v`。每个已安装的包管理器按稳定顺序检查。
- 语言生态以发行版默认用户身份从 `$HOME` 运行，并在 `PATH` 前添加常见用户路径（`~/.local/bin`、`~/.cargo/bin`、`~/go/bin`、`/usr/local/go/bin`、`~/.npm-global/bin`）。会忽略 `/mnt` 下的 Windows 互操作二进制文件和项目内的 `node_modules`，清除项目环境覆盖（`VIRTUAL_ENV`、`PYTHONPATH`、bundler 变量、`GOWORK`），并且 `pip` 只使用全局基础 Python 解释器（跳过虚拟环境）。支持：全局 `npm` 包（系统 npm 以及每个 nvm 管理的 Node 版本）、`nvm` Node 版本、`cargo install` 程序、全局 `pip` 包、`pipx` 环境、Ruby gem 以及通过 `go install` 安装的 Go 工具。
- 项目仓库及其本地依赖永远不会被检查或更新；项目内的 git 仓库和虚拟环境由开发者自行管理。

## 命令

系统包管理器通过 `wsl.exe` 以 root 身份、非交互方式运行，并设置 `LC_ALL=C`：

```text
wsl.exe -u root -d <distro> --exec env ...
```

| 管理器 | 检查 | 更新 | 卸载 |
| --- | --- | --- | --- |
| `apt` | `apt-get --just-print --quiet upgrade` | `apt-get -y install --only-upgrade <包>`，带非交互前端和 conffile 参数。 | `apt-get -y purge <包>`。 |
| `dnf` | `dnf -q --color=never check-update`（退出码 100 表示有更新）以及已安装版本。 | `dnf -y --color=never upgrade <包>`。 | `dnf -y --color=never remove <包>`。 |
| `pacman` | `pacman -Qu` | 完整执行 `pacman -Syu --noconfirm`；Arch 不支持部分升级，因此一行会更新整个系统。 | `pacman -R --noconfirm <包>`。 |
| `zypper` | `zypper --xmlout --non-interactive list-updates` | `zypper --non-interactive --auto-agree-with-licenses update <包>`。 | `zypper --non-interactive remove <包>`。 |

生态命令以默认用户身份通过 `sh`（nvm 使用 bash）运行，并设置 `LC_ALL=C`：

```text
wsl.exe -d <distro> --exec env LC_ALL=C sh -c <脚本>
```

| 管理器 | 检查 | 更新 | 卸载 |
| --- | --- | --- | --- |
| `npm` | 对系统 npm 和每个 nvm 管理的 Node 版本运行 `npm outdated -g --depth=0 --json`。 | `npm install -g <包>@latest`。 | `npm uninstall -g <包>`。 |
| `nvm` | 读取 `$NVM_DIR/versions/node` 下的版本目录；将每个已安装版本与 `nodejs.org/dist/index.json` 的最新 LTS 比较。 | `nvm install --reinstall-packages-from=<旧> <新>`，如果 `nvm alias default` 指向旧版本则一并切换。 | `nvm uninstall <版本>`；如果该版本正在使用，会先切换到其他已安装版本（或停用 nvm）并更新默认别名。 |
| `cargo` | 读取 `$CARGO_HOME/.crates2.json` 或 `.crates.toml`；注册表安装与 `crates.io` 比较。git 来源仅列入清单，不自动检查。 | `cargo install --force <crate>`（git 来源使用 `--git <url>`）。 | `cargo uninstall <crate>`。 |
| `pip` | 通过全局基础 Python 解释器运行 `python -m pip list --outdated --format=json`；跳过虚拟环境。 | `python -m pip install --upgrade <包>`。 | `python -m pip uninstall -y <包>`。 |
| `pipx` | `pipx list --json`；每个主包与 `pypi.org` 上的版本比较。 | `pipx upgrade <环境>`。 | `pipx uninstall <环境>`。 |
| `gem` | `gem outdated`；已安装版本来自 `gem list --local`。 | `gem update --no-document <gem>`。 | `gem uninstall -aIx <gem>`。 |
| `go` | 对 `GOBIN` 和 `GOPATH/bin` 中的每个二进制运行 `go version -m`；最新版本来自 `proxy.golang.org`。 | 使用二进制元数据记录的包路径运行 `go install <包路径>@latest`。 | 删除已安装的二进制文件。 |

如果 Debian 管理的 Python 依赖导致升级失败（`RECORD file not found`），会使用
`--ignore-installed` 重试，将新依赖安装到 `/usr/local` 而不删除系统副本。

只会列出和更改全局安装。项目仓库、虚拟环境、项目 `node_modules` 及其他项目本地依赖永远不会被 chipacabra 更新。

检查查询超时为 180 秒；单次更新超时为 15 分钟。

## WSL 内的 GitHub Releases

带有 `distro = "<发行版>"` 的 GitHub 规则针对该发行版。它的 `name` 必须匹配在其中发现的一个已安装生态包（例如 npm 包、crate、Python 包、gem、Go 工具或 nvm 管理的 Node 版本）。没有 `distro` 的主机规则照常工作。

- 未指定 `asset` / `assets` 模式时，Linux 安装包优先顺序为：`.deb`、`.rpm`、`.tar.gz`/`.tgz`/`.tar.xz`、`.zip`、`.AppImage`、`.sh`，并优先当前 CPU 架构。显式模式可以选择任意资源名称。
- 在 WSL 中安装需要规则中的 `sha256` 或 GitHub 发布的资源摘要与之匹配；普通 Linux 发行版内没有平台签名校验。文件会写入 Windows 临时目录并在安装后删除。
- 在发行版内以 root 身份：`.deb` 使用 `apt-get`（或 `dpkg -i`），`.rpm` 使用 `dnf`（或 `rpm -Uvh`），归档使用 `tar`/`unzip` 解压到 `silent_args` 指定的目录或 `/usr/local`，`.sh` 带 `silent_args` 运行，其他文件作为可执行文件安装到 `/usr/local/bin/<名称>`。
- 在 WSL 中通过 GitHub 安装的包不会自动卸载。

## 卸载与残留

WSL 软件包在 GUI 中与主机应用一样有卸载操作。预览会显示将在发行版内运行的确切命令；不需要 Windows 管理员提示，因为系统管理器命令在 WSL 内以 root 运行，生态命令以默认用户运行。

残留包列在 Windows 孤立条目旁边的 **Leftovers** 区域：

- **apt residual config**（`dpkg-query` 状态 `config-files`，显示为 `WSL config`）：已删除包遗留的配置文件；清理运行 `apt-get -y purge <包>`。
- **apt orphaned packages**（`apt-get --just-print autoremove`，显示为 `WSL orphan`）：不再被任何已安装包需要的自动依赖；清理会 purge 该包。
- **pacman orphans**（`pacman -Qtdq`，显示为 `WSL orphan`）：清理运行 `pacman -Rns --noconfirm <包>`。
- dnf（`repoquery --unneeded`）和 zypper（`packages --unneeded`）在命令可用时尽力检查；否则不报告该管理器的残留。

WSL 残留使用 `wsl:<发行版>:<管理器>:<类型>:<包>` 形式的 id，CLI 将其打印为 `leftover` 行，类型为 `wsl-config` 或 `wsl-orphan`。

## 错误与显示

- 失败的发行版或管理器会被记录为来源错误；其他发行版和管理器继续运行并保留其更新。
- 包名和 Linux 路径在传入 shell 命令前会被校验。
- 在 `cpc check` 和 TUI 中，WSL 更新的来源标签为 `wsl:<发行版>`。
- 在 GUI 中，它们按发行版显示在默认折叠的单独区域中。每行显示其管理器（`WSL · apt`、`WSL · npm` 等）以及适用时的变体目标（例如 nvm Node 版本），并带有自己的更新操作（`Update all in <发行版>` 或 `Update N in <发行版>`）。主 **Update** 按钮、**Select all** 和搜索过滤将它们与主机应用分开处理。
- `pacman` 行保持锁定，因为一行会更新整个发行版。
- WSL 软件包可以从 GUI 卸载；WSL 内的 GitHub 安装包需手动管理。
- WSL 支持仅限 Windows；在其他平台上该来源不生效。
