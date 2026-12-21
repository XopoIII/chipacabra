# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.8.0

Windows 和 macOS 上的语言生态来源、仅限全局安装的 WSL2 生态、面向 WSL 的 GitHub 规则，
以及更可靠的 Windows 卸载清理。

### 语言生态

- 在 Windows 和 macOS 上新增 `npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem` 和 `go`
  来源；它们的包会进入扫描清单和 **Up to date**，支持带命令预览的更新与卸载，且不会被视为无来源应用。
- 在 WSL2 发行版内加入相同的生态：系统 npm 和每个 nvm Node 版本的全局 npm 包、nvm Node
  版本、`cargo install` 程序、全局 pip 包、pipx 环境、gem 以及 Go 工具。项目仓库、虚拟环境和项目
  `node_modules` 永远不会被检查或更新。
- WSL 生态检查从 `$HOME` 运行，忽略 `/mnt` 和项目内 `node_modules`，清除项目环境覆盖，并且 pip
  只使用全局基础 Python 解释器。
- 更新键和 GUI 行包含生态变体（例如 nvm Node 版本），以便分别更新不同环境；WSL 行会显示其管理器和变体。

### GitHub Releases 与 WSL 规则

- GitHub 配置文件规则可以通过 `distro = "<名称>"` 指向 WSL 发行版。未指定资源模式时优先选择
  Linux 软件包和归档；在以 root 身份安装到发行版内之前，必须匹配规则中的 `sha256` 或 GitHub 资源摘要。
- 规则同步和 skip/upsert 身份包含 `distro`，使主机规则与 WSL 规则保持独立。

### 卸载与 GUI

- 修复了 Windows 提权卸载在卸载程序向 stderr 写入内容但退出码为 0 时误报失败的问题；路径清理会短暂重试，
  避免异步 NSIS 卸载程序产生虚假的“文件正在使用”警告。
- WSL 生态行显示管理器和变体标签，按行锁定 `pacman`，并支持生态包的卸载预览。
- 更新了英文、俄文和中文文档、README、配置示例和 `llms.txt`。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
