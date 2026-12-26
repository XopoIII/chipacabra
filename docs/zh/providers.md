# 扫描、更新来源与验证

[English](../providers.md) · [Русский](../ru/providers.md) · 简体中文

chipacabra 把工作分成两部分：扫描器构建已安装应用的清单，然后每个来源检查清单中是否有更新版本。多个来源的更新会合并成一个确定性的列表。

## Windows 清单

- **Uninstall 注册表**，位于 HKLM 和 HKCU，包含原生和 `WOW6432Node` 两个视图。带有 `SystemComponent`、`ParentKeyName`、补丁 `ReleaseType` 或空名称的条目会被跳过。条目标识是规范化的注册表键路径；MSI 产品代码会保留用于卸载和 `learn`。
- **安装目录**（`Program Files`、`%LocalAppData%`）用于发现没有卸载条目的应用。
- **AppX/MSIX 包**从每用户的 AppModel 仓库和每个包的 `AppxManifest.xml` 读取；framework 和 resource 包被跳过，未解析的 `ms-resource:` 名称回退为包标识。
- 可执行文件版本优先用 `pelite` 读取，失败时回退到 `GetFileVersionInfo`。字符串版本优先于固定版本，因为 `VS_FIXEDFILEINFO` 经常过时。`DisplayIcon` 指向引导程序的 Roblox 条目会使用同目录的 `Roblox*Beta.exe` 产品二进制获取元数据和版本。
- 所有记录的安装路径都消失的条目会被标记为孤立条目，成为待清理残留，而不再作为更新候选。

## macOS 清单

- `/Applications`、`~/Applications` 和 Setapp 目录下的 `.app` 包（最多向下三层，跳过隐藏目录），并由 `system_profiler SPApplicationsDataType` 和 Spotlight（`mdfind`）补充。
- 包元数据来自 `Info.plist`（XML 或二进制）；辅助包、更新器和组件会被过滤掉，系统副本让位于用户应用副本。
- Homebrew cask 和 formula、`pkgutil` 安装收据以及 App Store 收据为条目补充来源、cask token、App Store id 和 bundle id。
- 在代码中选择 Sparkle feed 而不使用 `SUFeedURL` 的应用，在存在 `SUPublicEDKey` 时按 bundle id 匹配；Ghostty（`com.mitchellh.ghostty`）使用官方稳定 appcast `https://release.files.ghostty.org/appcast.xml`。
- 条目身份为 `macos-app:<小写包路径>`。

## 语言生态

## Linux 清单

- 来自 `$XDG_DATA_HOME/applications`（默认 `~/.local/share/applications`）、`$XDG_DATA_DIRS/applications` 以及 Flatpak 和 Snap 导出目录的 **XDG 桌面条目**。相同 id 的条目按优先级保留第一个；跳过 `NoDisplay`、`Hidden`、非应用和过时条目。
- Flatpak 应用从 `flatpak list` 补充信息，Snap 包从 `snap list` 补充；它们的标识分别为 `flatpak:<id>` 和 `snap:<名称>`。
- 系统软件包（`apt`、`dnf`、`pacman`、`zypper`）单独列在 **系统软件包** 分类中，包含已安装和可升级版本。
- 发行版软件包通过拥有桌面条目或可执行文件的包管理器卸载。`cpc` 从不以 root 运行：特权命令逐条通过 `sudo`（在终端完成 `sudo -v` 授权后）或 `pkexec` 执行。

在 Windows、macOS 和 Linux 上，扫描器也会列出语言生态包；在 WSL2 内会对每个发行版检查相同的生态（见 [WSL2 更新](wsl.md)）。

- 全局 `npm` 包，每个 nvm 管理的 Node 版本作为单独目标。
- 通过 `nvm` 安装的 Node 版本（Unix nvm 和 nvm-windows），与最新 LTS 发布比较。
- 通过 `cargo install` 安装的 crate，从 `$CARGO_HOME/.crates2.json` 或 `.crates.toml` 发现；注册表安装与 crates.io 比较，git 来源仅列出而不自动检查。
- `pip` 的 Python 包和 `pipx` 的隔离应用（与 PyPI 比较），以及 WSL 内的 Python 包。
- `gem` 的 Ruby gem 和通过 `go install` 安装的 Go 工具（与 `proxy.golang.org` 比较）。

在 WSL2 内只检查全局安装：项目仓库、git 克隆、虚拟环境和项目本地 `node_modules` 永远不会被检查或更新。
生态包在已是最新时显示在 **Up to date**，永远不会列为无来源；更新使用与其他来源相同的跳过/配置文件机制。

## 更新来源

| 来源 | 平台 | 如何检查 | 如何更新 |
| --- | --- | --- | --- |
| `winget` | Windows | `winget upgrade --include-unknown --disable-interactivity`，解析表格并与清单匹配；固定的 id 和 Roblox 包（winget 按引导程序为其定版本）被隐藏；发布日期来自并行的 `winget show` 调用。 | `winget upgrade --id <id> --exact [--source <source>] --silent`，带协议和无交互标志。 |
| `roblox` | Windows | 通过 `Roblox\Versions\version-*` 安装目录发现 Roblox Player 和 Studio，并从 `Roblox*Beta.exe` 读取已安装版本；向 `clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer` 或 `WindowsStudio64`（`channel/LIVE`）查询当前部署并链接对应版本的发布说明页面。 | 从 `setup.rbxcdn.com` 下载对应版本的安装程序，验证 Authenticode 后以 `version-<hash>` 参数运行。 |
| `scoop` | Windows | 从 `~/scoop/apps/*/current/manifest.json` 和 `$SCOOP_GLOBAL` 发现包，并用 `scoop status` 检查过期包；未安装 Scoop 时返回空结果。 | 通过 `cmd /C scoop` 执行 `scoop update <名称>` 和 `scoop uninstall <名称>`。 |
| `chocolatey` | Windows | 从 Chocolatey `lib` 目录（`.nuspec`）发现包，并运行 `choco outdated -r --no-progress`；跳过固定版本的包。 | 通过一次 UAC 提权执行 `choco upgrade`/`uninstall`。 |
| `msstore` | Windows | `winget upgrade --source msstore --include-unknown --disable-interactivity`，只保留 `msstore` 行（不做 UI 自动化）；显式配置规则从公开的 Microsoft Store 显示目录解析最新的兼容包版本，失败时回退到 `winget show`。 | `winget install --id <id> --exact --source msstore --silent ...`（Store 会就地更新已安装的包）。 |
| `wsl` | Windows | 每个 WSL2 发行版：全局系统包（`apt`、`dnf`、`pacman`、`zypper`）和全局语言生态（`npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem`、`go`）；跳过项目本地包。见 [WSL2 更新](wsl.md)。 | 在发行版内非交互升级：系统管理器以 root 运行，生态以默认用户运行。 |
| `npm` | 全部 | 对系统 npm 和每个 nvm 管理的 Node 版本运行 `npm outdated -g --depth=0 --json`。 | `npm install -g <包>@latest`；使用 `npm uninstall -g` 卸载。 |
| `nvm` | 全部 | 将已安装的 nvm Node 版本与 `nodejs.org/dist/index.json` 的最新 LTS 比较。 | `nvm install --reinstall-packages-from=<旧> <新>`，必要时更新 default 别名。 |
| `cargo` | 全部 | 读取 Cargo 元数据文件并将注册表 crate 与 crates.io 比较。 | `cargo install --force <crate>`（或 `--git <url>`）；使用 `cargo uninstall` 卸载。 |
| `pip` | 全部 | `pip list --outdated --format=json`，并回退到其他解释器。 | `pip install --upgrade <包>`；使用 `pip uninstall -y` 卸载。 |
| `pipx` | 全部 | `pipx list --json`，并为每个主包查询 PyPI 版本。 | `pipx upgrade <环境>`；使用 `pipx uninstall` 卸载。 |
| `gem` | 全部 | `gem outdated`；已安装版本来自 `gem list --local`。 | `gem update --no-document <gem>`；使用 `gem uninstall -aIx` 卸载。 |
| `go` | 全部 | 对 `GOBIN`/`GOPATH/bin` 中的二进制运行 `go version -m`；最新版本来自 `proxy.golang.org`。 | `go install <模块>@latest`；卸载会删除已安装的二进制。 |
| `drivers` | Windows | Windows Update Agent COM API（`Microsoft.Update.Session`）搜索 Microsoft Update 提供的可见 `Type='Driver'` 更新；已安装版本通过 `Win32_PnPSignedDriver` 按设备名称匹配，不比已安装版本新的更新会被跳过。会从驱动标题解析可用版本；没有版本时显示 `latest` 和驱动发布日期。 | 通过一个提权的 PowerShell 辅助程序（UAC）使用 Windows Update Agent 下载并安装选中的更新；Windows 在安装时强制验证驱动签名。卸载驱动行会用 `pnputil /delete-driver ... /uninstall /force` 移除绑定的第三方 `oemNN.inf` 包；没有已安装包时则隐藏 Windows Update 中的提议。 |
| `windows-update` | Windows | Windows Update Agent COM API 搜索可见的 `Type='Software'` 更新（安全、关键、累积和功能更新）；跳过预览（`BrowseOnly`）条目，KB 编号显示为可用版本。 | 通过一个提权的 PowerShell 辅助程序（UAC）使用 Windows Update Agent 下载并安装选中更新，必要时接受 EULA。安装后可能需要重启。 |
| `brew` | macOS | `brew outdated --json=v2 --greedy`；固定包被跳过；cask 按紧凑名称匹配 `.app` 包，未匹配的 cask/formula 成为合成条目。 | `brew upgrade --cask <token>` 或 `brew upgrade <名称>`，禁用自动更新、提示和分析并设置 `NONINTERACTIVE=1`。 |
| `appstore` | macOS | 按 bundle id 查询公开的 iTunes Lookup API，使用 ETag 缓存并遵守最低 macOS 版本要求。 | `mas update <adam-id>` 并请求管理员权限；当 `mas` 下载后卡住时，保留已下载的包，以 root 安装并验证包版本。 |
| `macports` | macOS | 通过 `port -q installed` 发现已安装端口，并用 `port -q outdated` 检查（`名称 已安装 < 可用`）；未安装 MacPorts 时返回空结果。 | 验证端口名后通过 `osascript`（`with administrator privileges`）以管理员身份运行 `port upgrade <名称>` 和 `port uninstall <名称>`。 |
| `sparkle` | macOS | 从 `Info.plist` 读取 `SUFeedURL` 和 `SUPublicEDKey`（以及 Ghostty 等由 delegate 提供的已知 feed），获取 appcast（ETag 缓存、重试和过期缓存回退），选择与本机 OS 版本、通道和硬件兼容的最新条目。 | 下载归档、验证 EdDSA 签名并安装归档。 |
| `macos-update` | macOS | 在 C 区域设置下运行 `/usr/sbin/softwareupdate --list`；解析标题、版本、推荐和需要重启标志。 | 通过一次 `osascript` 管理员提示运行 `softwareupdate --install <label>`。不会自动重启 Mac。 |
| `linux` | Linux | 检测 `apt`、`dnf`、`pacman` 和 `zypper`；检查 `apt-get --just-print upgrade`、`dnf check-update`、`pacman -Qu` 或 `zypper list-updates`。已安装的包列在 **系统软件包** 分类中，升级显示在 **System** 分区。 | 通过发行版管理器非交互升级，一次运行一条特权命令。 |
| `flatpak` | Linux | `flatpak list --app` 和 `flatpak remote-ls --app --updates`。 | `flatpak update --noninteractive -y <id>`；使用 `flatpak uninstall` 卸载。 |
| `firmware` | Linux | `fwupdmgr get-updates --json`；将提供固件发布的设备与已安装版本匹配。 | 刷新元数据并以 root 身份通过 `sudo` 或 `pkexec` 运行 `fwupdmgr update -y --no-reboot-check <device>`。 |
| `flatpak-runtime` | Linux | `flatpak list --runtime` 和 `flatpak remote-ls --runtime --updates`；按完整引用匹配运行时并显示在 System 分区。 | `flatpak update --noninteractive -y <ref>`。 |
| `snap` | Linux | `snap list` 和 `snap refresh --list`。 | 以 root 运行 `snap refresh <名称>`；使用 `snap remove` 卸载。 |
| `github` | 全部 | 配置文件规则将应用映射到仓库；向 GitHub API 请求最新发布并比较版本。带有 `distro` 的规则针对该 WSL 发行版内的生态包。 | 下载选中的包，检查 SHA-256，验证安装程序并静默运行。对于 WSL 规则，在必需的校验和检查后将 Linux 资源安装到发行版内。在 Linux 主机上则运行带强制校验和的 Linux 资源安装器：软件包通过发行版管理器安装，其他格式安装到 `~/.local`。 |

## 系统更新

操作系统更新不与应用更新列表混合，而是在 TUI 和桌面 GUI 的独立顶级 **System** 分区中显示。
包括 Windows Update（系统更新和驱动）、macOS `softwareupdate`、Linux 发行版软件包、固件（`fwupd`）
以及 Flatpak 运行时。系统更新忽略配置文件中的跳过规则，不能跳过或卸载，安装使用平台自身经过验证的机制
（Windows Update Agent、`softwareupdate`、发行版仓库）；chipacabra 从不以 root 运行，只通过现有的
UAC、`osascript`、`sudo` 或 `pkexec` 辅助程序请求提权。部分更新需要重启，由用户手动执行。

### GitHub Releases 细节

- 仓库元数据、发布和仓库搜索都缓存在 `<cache>/chipacabra/github`，通过 `ETag` 重新验证。使用 `cpc auth login` 登录或设置 `GITHUB_TOKEN`/`GH_TOKEN` 可提高请求限额。
- 发布日期：`available_released` 来自 `published_at`；已安装版本的发布日期会尽力通过 `v<版本>` 和 `<版本>` 标签查找。
- 发布说明（`release_notes`）来自发布的 `body`；`release_url` 是其 `html_url`。Sparkle 从 appcast 条目的 `<description>` 和 `<link>` 或 `<sparkle:fullReleaseNotesLink>` 填充，App Store 从 `releaseNotes` 和 `trackViewUrl` 填充。
- 安装包选择只保留当前平台的安装程序：Windows 上为 `.exe`/`.msi`（优先 MSI），macOS 上按 `.dmg`/`.pkg`/`.zip` 顺序优先，Linux 上为 Linux 软件包和归档。当前 `os-arch` 或 `os` 的 `assets` 条目优先于旧的 `asset`；`learn --asset` 和 GUI 安装包选择器会把它保存到当前平台的 `assets`。
- `silent_args` 按 Windows 引号规则拆分。
- 下载的安装程序写入唯一的临时目录，安装结束或失败后删除。
- 带有 `distro = "<发行版>"` 的规则针对该 WSL 发行版内已安装的生态包。未指定 `asset`/`assets` 模式时，Linux 资源按 `.deb`、`.rpm`、`.tar.gz`/`.tgz`/`.tar.xz`、`.zip`、`.AppImage`、`.sh` 顺序并优先 CPU 架构选择。WSL 安装需要规则中的 `sha256` 或 GitHub 资源摘要，并在发行版内以 root 身份安装（`.deb` 使用 `apt-get`/`dpkg`，`.rpm` 使用 `dnf`/`rpm`，归档解压到 `silent_args` 或 `/usr/local`，`.sh` 带 `silent_args` 运行，其他文件安装到 `/usr/local/bin`）。通过 GitHub 安装的 WSL 包不会自动卸载。
- Linux 主机的宿主规则使用相同的 Linux 资源选择和强制 SHA-256 校验。`.deb`/`.rpm` 包通过发行版管理器以管理员权限安装；AppImage 和二进制放入 `~/.local/bin`，归档解压到 `~/.local/opt/<名称>`（或 `silent_args`），`.sh` 以用户身份运行。特权命令通过 `sudo`（终端授权后）或 `pkexec` 执行；没有终端的桌面 GUI 使用 `pkexec`。

## 结果合并

- 自更新或由系统/厂商管理的 Windows 组件（Steam 内容、Office Click-to-Run、Visual Studio Installer/SDK 组件、Windows Update 组件、NVIDIA/Intel/Realtek 驱动和 HP 打印机软件）被视为已管理（`steam`、`office`、`visual-studio`、`windows-update`、`nvidia`、`intel`、`realtek`、`hp`），显示在 **已是最新** 而不是 **无来源**。
- 没有自动来源的厂商应用（CryptoPro、Rostelecom）仍留在 **无来源**，并给出具体说明。
- 排序是确定性的：来源优先级（`roblox`/`brew`/`winget`，然后 `scoop`/`chocolatey`/`macports`/`msstore`/`appstore`/`linux`/`flatpak`/`snap`，然后 `sparkle`、`github`、`wsl`、`drivers`，然后是语言生态 `npm`、`nvm`、`cargo`、`pip`、`pipx`、`gem` 和 `go`），然后按规范化应用名称、包 id、来源和条目标识排序。
- 每个已安装应用只保留一个更新；优先级更高的来源获胜。
- 来源检查会同时返回更新和部分错误。失败的 GitHub 规则或失败的 WSL 发行版会被记录，其余检查继续。
- 为孤立清单条目报告的更新会被丢弃。

## 验证

每个下载的安装程序在执行前都会被检查；策略见 [安全与信任](security.md)。

- **SHA-256** —— 规则中的 `sha256` 或 GitHub 发布的包摘要；接受 `sha256:` 前缀。
- **Windows** —— 通过 `WinVerifyTrust` 验证 Authenticode，使用缓存的信任状态且不显示 UI。
- **macOS `.pkg`** —— `pkgutil --check-signature` 和 `spctl --assess --type install`。
- **macOS 包和可执行文件** —— `codesign --verify --deep --strict` 和 `spctl --assess --type execute`；两者都需要，因为单独 `codesign` 会接受 ad-hoc 和自签名。
- **Sparkle** —— 归档的 EdDSA 签名对照应用的 `SUPublicEDKey` 验证。
- **Linux GitHub 资源** —— Linux 主机和 WSL 中都要求与规则 `sha256` 或 GitHub 资源摘要匹配的值；普通 Linux 发行版没有平台签名校验，因此校验和是信任基础。发行版软件包依赖其仓库签名。
- 在没有签名校验的平台上，会拒绝直接运行安装程序。
