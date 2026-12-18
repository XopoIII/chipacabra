# WSL2 更新

[English](../wsl.md) · [Русский](../ru/wsl.md) · 简体中文

在 Windows 上，`wsl` 来源检查每个已注册 WSL2 发行版内的软件包。不需要配置规则：发行版和包管理器会自动发现。

## 发现

- 从当前用户的注册表键 `Software\Microsoft\Windows\CurrentVersion\Lxss` 读取 WSL2 发行版；只包含 `Version = 2` 的条目，按名称排序。
- 在每个发行版内运行探测，对 `apt-get`、`dnf`、`pacman` 和 `zypper` 执行 `command -v`。每个已安装的包管理器按稳定顺序检查。

## 命令

所有命令都通过 `wsl.exe` 以 root 身份、非交互方式运行，并设置 `LC_ALL=C`：

```text
wsl.exe -u root -d <distro> --exec env ...
```

| 管理器 | 检查 | 更新 |
| --- | --- | --- |
| `apt` | `apt-get --just-print --quiet upgrade` | `apt-get -y install --only-upgrade <包>`，带非交互前端和 conffile 参数。 |
| `dnf` | `dnf -q --color=never check-update`（退出码 100 表示有更新）以及已安装版本。 | `dnf -y --color=never upgrade <包>`。 |
| `pacman` | `pacman -Qu` | 完整执行 `pacman -Syu --noconfirm`；Arch 不支持部分升级，因此一行会更新整个系统。 |
| `zypper` | `zypper --xmlout --non-interactive list-updates` | `zypper --non-interactive --auto-agree-with-licenses update <包>`。 |

检查查询超时为 180 秒；单次更新超时为 15 分钟。

## 错误与显示

- 失败的发行版或包管理器会被记录为来源错误；其他发行版和管理器继续运行并保留其更新。
- 包名在作为单个非选项参数传递前会被校验。
- 在 `cpc check` 和 TUI 中，WSL 更新的来源标签为 `wsl:<distro>`。
- 在 GUI 中，它们按发行版显示在默认折叠的单独区域中，并带有自己的更新操作（`Update all in <distro>` 或 `Update N in <distro>`）。主 **Update** 按钮、**Select all** 和搜索过滤将它们与主机应用分开处理。
- WSL 软件包无法从 GUI 卸载，请在发行版中使用其包管理器。
- WSL 支持仅限 Windows；在其他平台上该来源不生效。
