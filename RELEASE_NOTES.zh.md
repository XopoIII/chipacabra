# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.10.0

实时安装进度、可取消的更新批次、批量卸载、更稳健的提权 helper，以及更可靠的 winget 和 pip 更新。

### 主要更新

- 实时安装进度显示下载字节数、总大小和速度、winget 阶段、重试提示和耗时计时器。成功项目立即从更新列表移除，失败项目保留并显示简短的首行错误，完整详情在活动记录中。
- 悬停在禁用的“更新”按钮上会显示“停止”按钮，终止当前进程树并停止剩余项目，已完成的更新保持生效。
- 支持从更新标签页、应用标签页和 WSL2 发行版批量卸载，提供统一预览、进度、逐项结果和单独重试；宿主机卸载共享一次 UAC 提示。
- 提权 helper 自行维护操作日志、历史记录、active-operation journal 和心跳：关闭 GUI 不会中断批次，重启后会重新连接实时进度或记录中断标记。
- 设置中列出 GitHub 上的配置 Gist，可选择并关联另一台机器的 Gist；GitHub 设备代码提供复制按钮。
- winget 临时网络错误最多重试三次；PowerShell 从 MSI 升级到 MSIX 时先卸载旧版本，失效条目尝试直接安装，并在一次重试前关闭阻塞应用。pip 自升级通过 `python -m pip` 重试，并传入 `--break-system-packages`，旧版 pip 自动回退。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
