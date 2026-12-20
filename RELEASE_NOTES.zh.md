# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文


## chipacabra v0.6.0

Windows 和 macOS 上的更新来源、同步、诊断与 TUI 改进。

### 更新来源与清理

- Scoop、Chocolatey 和 MacPorts 包现在从各自的清单和数据库中发现，加入受管理清单，并通过各自的包管理器卸载。
- Chocolatey 的升级和卸载通过一次 UAC 提权执行；MacPorts 使用管理员授权提示。
- Windows 会检测 `AppData` 中仅供复核的孤立数据以及指向缺失可执行文件的计划任务；`cpc orphans [--json]` 单独列出复核数据。Leftovers 标题显示总可释放空间，阻塞进程检测使用 Windows Restart Manager API。
- `doctor` 检查 Windows Update 驱动来源并显示最近的来源错误；令牌检查显示 API 配额重置时间。

### GitHub 来源与同步

- GitHub 规则把显式选择的安装包保存到当前平台的 `assets`；GUI 来源对话框新增安装包下拉框（自动模式不固定安装包）。仓库搜索使用 ETag 缓存，候选评分更准确。
- TUI 在搜索结果不明确时可以挑选候选，也可手动输入 URL/`owner/repo`。
- 私有 Gist 同步在并发修改时有限重试，显示 Gist 链接、上次同步摘要和逐行冲突，CLI/TUI 在修改跳过后推送，并新增单独确认的 **Delete Gist** 操作。本地设置使用 `0600` 权限。

### 诊断与细节

- Tauri 登录命令改用文档中的名称，TUI 底栏报告配置同步错误。
- 英文、俄文和中文文档已更新，包括贡献者 OAuth App 注册说明。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
