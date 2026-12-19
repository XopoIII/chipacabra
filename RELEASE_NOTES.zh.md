# 发布说明

[English](RELEASE_NOTES.md) · [Русский](RELEASE_NOTES.ru.md) · 简体中文

## chipacabra v0.5.0

诊断、GitHub 来源查找、浏览器登录以及多机配置同步。

### 诊断与来源查找

- 底部的 **doctor** 徽标现在可点击：打开面板显示所有环境检查、详情和 **Check again**。来源错误会逐条显示。
- **No update source** 行通过 `?` 按钮解释应用为什么没有更新来源。
- 更智能的 GitHub 搜索会拆分 CamelCase 单词、执行多次查询并比较仓库所有者与发布者；`AmneziaVPN` 现在可以找到 `amnezia-vpn/amnezia-client`。
- **Find source** 打开仓库选择器，显示候选详情（描述、星标、语言、最后推送、archived/fork）、支持手动输入 GitHub 链接或 `owner/repo`，并在保存前预览最新发布版和兼容安装包。
- `cpc learn` 接受 GitHub 链接（包括 `.git` 和发布页面链接）；歧义匹配时会显示更详细的候选。

### GitHub 登录与 API 限额

- **Sign in with GitHub** 使用内置 chipacabra OAuth 应用的 OAuth Device Flow：点击后自动在浏览器打开并显示一次性代码。个人访问令牌仍可作为后备方案。
- 令牌保存在 macOS Keychain 或 Windows 凭据管理器中；`GITHUB_TOKEN` 和 `GH_TOKEN` 仍是环境变量后备。密钥永远不会进入配置、日志、诊断或同步文件。
- 新的 **Settings** 对话框：显示 GitHub 账号状态、API 配额、登录/退出以及令牌输入。
- 统一的 GitHub 客户端会报告认证与限流错误及重置时间；`cpc auth login|status|logout` 和 `cpc doctor` 使用同一账号。

### 配置同步与平台安装包

- 私有 **GitHub Gist** 同步：设置中的 **Sync across machines** 可以启用、关联、执行 **Sync now** 和断开。GUI、CLI 和 TUI 会在检查前拉取，并在 `learn`/skip 后推送；冲突会报告且不会覆盖任一方配置。
- 配置规则新增 `assets` 字段，保存按平台/架构区分的安装包模式（`macos-aarch64`、`windows-x86_64` 等）；旧 `asset` 保持兼容。GitHub 发布优先选择当前 CPU 架构。
- `cpc sync` 除 `--remote` 外还支持 `--gist` 和 `--id <gist-id-or-url>`。
- 优化设置界面布局：控件对齐、分区清晰、错误提示紧凑。

### 文档与发布流程

- 新增从首个公开版本开始的三语 `CHANGELOG.md` / `CHANGELOG.ru.md` / `CHANGELOG.zh.md`，以及三语发布说明。
- Pre-commit 钩子现在执行与 CI 相同的全部检查；同时更新了本地文档与工具配置。

### 重要

- 发布不附带二进制文件；请使用 `cargo build` 和 `tauri build` 从源码构建。
- OAuth 登录使用公开的 chipacabra GitHub OAuth 应用；Device Flow 不需要也不保存 client secret。

完整历史见 [CHANGELOG.zh.md](CHANGELOG.zh.md)。
