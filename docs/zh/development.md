# 构建与开发

[English](../development.md) · [Русский](../ru/development.md) · 简体中文

## 要求

- Rust 1.98 或更高版本（edition 2024）。GUI crate 声明了自己的 rust-version。
- GUI 和文档站点需要 Node.js 22.12 或更高版本；CI 对 GUI 使用 Node 24，对站点使用当前 LTS。
- 平台工具：Windows 上的 WebView2，macOS 上用于 GUI 的 Xcode 命令行工具；Linux 上
  需要 `libwebkit2gtk-4.1-dev`、`libgtk-3-dev`、`libayatana-appindicator3-dev`、
  `librsvg2-dev`、`patchelf` 和 `libxdo-dev`。

## Pre-commit 与发布说明

运行一次 `lefthook install` 安装 git hook。pre-commit 会运行与 CI 相同的检查：格式化（core 和 GUI）、静态检查、`taplo`、`actionlint`、`shellcheck`、文档站点构建、`cargo deny`（core 和 GUI）、`cargo machete`、core 的构建/clippy/nextest，以及 GUI 构建、前端覆盖率、clippy、测试和构建。需要本地工具：`lefthook`、`taplo`、`actionlint`、`shellcheck`、`cargo-deny`、`cargo-machete`、`cargo-nextest`、Node.js/npm 以及平台 Tauri 前置条件。

发布说明和更新日志与 README 一样使用英语、俄语和中文：`RELEASE_NOTES.md` / `RELEASE_NOTES.ru.md` / `RELEASE_NOTES.zh.md` 和 `CHANGELOG.md` / `CHANGELOG.ru.md` / `CHANGELOG.zh.md`。每次发布都要同步维护三个版本。

## 发布

发布从 `main` 切出：

1. 更新 `Cargo.toml`、`crates/chipacabra-gui/Cargo.toml`、
   `crates/chipacabra-gui/tauri.conf.json`、`crates/chipacabra-gui/ui/package.json`、
   `crates/chipacabra-gui/ui/package-lock.json`、
   `crates/chipacabra-gui/ui/src/components/Sidebar.tsx` 和三个 README 徽章中的版本，
   然后用三种语言更新 `CHANGELOG*.md` 与 `RELEASE_NOTES*.md`。
2. 提交，在发布提交上创建带注释的 `vX.Y.Z` 标签并推送标签。
3. `.github/workflows/release.yml` 会检查标签是否与所有项目版本一致，构建适用于
   Windows x64、macOS arm64/x86_64 和 Linux x64 的 `cpc`，以及 Tauri 桌面应用（macOS
   上的 `.app` 归档、Windows 上的当前用户 NSIS 安装程序、Linux 上的归档和 `.deb`），
   对二进制文件和包元数据做冒烟测试，并将归档、`SHA256SUMS`、`scripts/install.sh`、
   `scripts/install.ps1` 以及
   GitHub 构建来源证明发布到 GitHub Release。带预发布后缀的标签会作为 prerelease
   发布。重新运行 workflow 会覆盖上传现有发布的资源。

## 核心 workspace

```sh
cargo build
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
```

CI 在 Linux x86_64、macOS aarch64 和 Windows x86_64 上运行 `cargo build --locked`、`cargo clippy --all-targets --locked -- -D warnings` 和 `cargo nextest run --locked`。

`.github/workflows/ci.yml` 中的其他检查：

- `sh scripts/check-file-size.sh` —— 每个被跟踪的 `.rs` 文件不得超过 500 行。
- `taplo fmt --check` —— TOML 格式。
- `actionlint` —— workflow 语法。
- `sh scripts/check-actions.sh` —— 每个 workflow action 都固定到完整 commit SHA，
  且 workflow 不从可变分支下载脚本。
- `cargo deny check` —— 依赖策略（core 和 GUI）。
- `cargo machete` —— 未使用的依赖。

文档检查：

```sh
sh scripts/check-english.sh      # 除翻译镜像外只允许英文
sh scripts/check-docs.sh         # 英文页面都有 ru 和 zh 镜像
sh scripts/check-links.sh        # 相对链接都指向存在的文件
```

## GUI

GUI 是 `crates/chipacabra-gui` 中的独立 workspace，避免 Tauri/WebView 依赖进入核心 workspace。

```sh
npm ci --prefix crates/chipacabra-gui/ui
npm run build --prefix crates/chipacabra-gui/ui
npm run test:coverage --prefix crates/chipacabra-gui/ui
cargo clippy --manifest-path crates/chipacabra-gui/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path crates/chipacabra-gui/Cargo.toml --locked
cargo build --manifest-path crates/chipacabra-gui/Cargo.toml --locked
```

前端测试使用 Vitest + jsdom。覆盖率阈值：语句 99%，分支/函数 98%，行 100%。`styles.test.ts` 是视觉契约：系统浅色/深色 token、无 backdrop-filter 的不透明窗口、整像素可读字号、`App.tsx` 渲染的每个 class 都有样式、每个 CSS 变量都有定义。Rust GUI 测试位于 `crates/chipacabra-gui/src/tests.rs`。

运行应用和 UI 契约见 [桌面 GUI 与卸载](gui.md)。

## 文档站点

事实来源是 Markdown：`README*.md` 和 `docs/`。`site/` 是支持三种语言（`en`、`ru`、`zh`）的 Astro Starlight 站点。`scripts/build-docs-site.mjs` 在每次 `dev`/`build` 前从 Markdown 生成 Starlight 内容树和侧边栏，并在内部链接无法映射到页面或仓库文件时失败。

```sh
cd site
npm ci
npm run build
```

生成的内容树（`site/src/content/docs`、`site/src/sidebar.generated.mjs`）、`node_modules`、`dist` 和 `.astro` 都被 git 忽略。英文页面是权威版本；翻译位于 `docs/ru/` 和 `docs/zh/`，应保持相同的文件名。推送到 `main` 且涉及文档或站点的提交会通过 `.github/workflows/docs.yml` 构建并部署到 GitHub Pages。

## GitHub OAuth App

Device Flow 使用公开的 OAuth 应用 client id，而不是密钥。内置 id 位于
`crates/chipacabra-core/src/github_auth.rs`（`BUILTIN_CLIENT_ID`）；开发或 fork 时可用
`CHIPACABRA_GITHUB_CLIENT_ID` 覆盖。注册自己的应用：GitHub Settings → Developer
settings → OAuth Apps → **New OAuth App**，启用 **Device Flow**，并请求 `gist read:user`
scope。同一个令牌用于仓库搜索、发布、账号状态和私有 Gist 同步。

- 自更新签名使用 Tauri/Minisign 密钥对：`TAURI_SIGNING_PRIVATE_KEY` 保存在 GitHub Actions secret 中（本仓库无密码）；公钥内嵌在 `tauri.conf.json` 和 `crates/chipacabra-core/src/self_update/manifest.rs`。CLI 清单使用 `tauri signer sign --app-version` 签名。轮换密钥需要发布包含新公钥的版本并在过渡期间继续接受旧密钥；丢失私钥将无法更新已安装的副本。

## 目录结构

```
crates/chipacabra-core    # 无 UI、无运行时：扫描、模型、匹配、版本规范化、
                          # 提供程序、配置、卸载、验证
crates/chipacabra-app     # 共享用例：检查/安装会话、清理、卸载、诊断、
                          # 设置、事件、取消和 DTO
crates/chipacabra-cli     # 基于 app 的轻前端：`cpc` CLI 与 ratatui TUI
crates/chipacabra-gui     # Tauri v2 宿主 + `ui/` 中的 SolidJS 2 前端
configs/apps.example.toml # 示例配置；真实的 apps.toml 保持私有
docs/                     # 英文、俄文和中文文档
site/                     # Astro Starlight 文档站点
scripts/                  # 仓库检查和辅助脚本
```

## 应用层

`chipacabra-app` 负责所有前端的用例编排。它不依赖 clap、ratatui 或 Tauri，不打印也不询问确认；破坏性操作采用两阶段流程（`plan_*` 后 `execute_*`）。进度和逐项结果通过 `AppEvent` 回调传递，取消使用 `OperationContext` 和带作用域的 `CancelToken`（旧的进程级标志仍作为后备）。CLI、TUI 和 GUI 只负责解析输入、确认操作、渲染事件以及实现托盘、Touch ID 或提权助手等平台能力。

## 硬性规则

- workspace 全局禁止 `unsafe_code`。唯一例外是 `crates/chipacabra-core/src/scan/windows/version_winapi.rs` 和 `crates/chipacabra-core/src/verify/wintrust.rs`，每个都带有 `#[expect(unsafe_code, reason = ...)]`，且每个块都有 `// SAFETY:` 注释。
- 生产代码禁止 `unwrap`、`expect`、`panic`、`todo!` 和 `unimplemented!`；测试中可以使用。
- 超过 500 行的 `.rs` 文件必须拆分为模块。
- 禁止 `HashMap`：使用 `BTreeMap`（确定性输出）或显式 hasher。
- 确定性输出很重要：更新列表不能依赖枚举顺序。
- 配置文件（`apps.toml`）和其他本机状态永远不会提交。
- 项目产物使用英文书写；只有翻译镜像（`README.<lang>.md`、`docs/<lang>/`、`site/i18n/<lang>.mjs`、`site/content/<lang>/`）以及桌面 GUI 的翻译目录 `crates/chipacabra-gui/ui/src/i18n/` 使用其他语言。
- 不要提交 `PLAN.md`、`AGENTS.md` 或其他工作笔记。
