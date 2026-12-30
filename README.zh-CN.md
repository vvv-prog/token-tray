<h1 align="center">TokenTray</h1>

<p align="center">
  <strong>在 Windows 托盘和 Mac 菜单栏查看 AI 编程额度、重置时间和 CLI 更新。</strong><br>
  <a href="https://github.com/vvv-prog/token-tray/releases/tag/v0.2.10"><img alt="Windows v0.2.10" src="https://img.shields.io/badge/Windows-v0.2.10-2563a0?style=flat-square"></a>
  <a href="https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15"><img alt="macOS v0.4.15 Preview" src="docs/badges/macos-v0.4.15.svg"></a>
  <a href="https://github.com/vvv-prog/token-tray/releases"><img alt="累计下载次数" src="docs/badges/downloads.svg"></a>
  <a href="LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/license-MITNC--1.0-805AD5?style=flat-square"></a>
</p>

[English](README.md) · [**下载**](#下载与版本) · [平台对比](#平台对比) · [Windows 指南](#windows-系统托盘) · [Mac 指南](#macos-菜单栏) · [所有版本](https://github.com/vvv-prog/token-tray/releases)

<p align="center">
  <a href="docs/demo/tokentray-windows-zh-CN.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/tokentray-windows-zh-CN.png">
      <source type="image/webp" srcset="docs/demo/tokentray-windows-zh-CN.webp">
      <img src="docs/demo/tokentray-windows-zh-CN.png" width="49%" alt="TokenTray Windows 实机演示。用模拟数据展示额度预警、已用模式和 CLI 批量更新。">
    </picture>
  </a>
  <a href="docs/demo/tokentray-mac-zh-CN.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/tokentray-mac-zh-CN.png">
      <source type="image/webp" srcset="docs/demo/tokentray-mac-zh-CN.webp">
      <img src="docs/demo/tokentray-mac-zh-CN.png" width="49%" alt="TokenTray macOS 功能演示，使用模拟数据展示菜单栏额度轮播、剩余额度对比和 CLI 更新检查。">
    </picture>
  </a>
</p>

## 为什么用 TokenTray

- **一处查看额度。** 沿用已有登录状态，集中查看哪些 AI 编程工具还有额度、何时重置。
- **及时发现余量不足。** 玻璃面板用橙色标出剩余不足 10% 的额度，低于 5% 时变为红色。支持双周期的工具会分别显示 5 小时和每周额度。
- **管理命令行工具（CLI）。** 查看已安装版本，单独或批量更新支持的工具。自动更新默认关闭，具体能力取决于安装渠道。

## 下载与版本

| 平台与安装方式 | 当前版本 | 下载 |
|---|---|---|
| Windows x64 · 安装版（推荐一般用户） | [v0.2.10 正式版](https://github.com/vvv-prog/token-tray/releases/tag/v0.2.10) | [下载安装包](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray-setup-x64.exe) · [SHA-256](https://github.com/vvv-prog/token-tray/releases/latest/download/SHA256SUMS-setup.txt) |
| Windows x64 · 便携版 | [v0.2.10 正式版](https://github.com/vvv-prog/token-tray/releases/tag/v0.2.10) | [免安装 EXE](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe) · [SHA-256](https://github.com/vvv-prog/token-tray/releases/latest/download/SHA256SUMS.txt) |
| macOS · Apple Silicon | [v0.4.15 预览版](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15) | [下载 ZIP](https://github.com/vvv-prog/token-tray/releases/download/macos-v0.4.15/TokenTray-0.4.15-macos-arm64.zip) · [SHA-256](https://github.com/vvv-prog/token-tray/releases/download/macos-v0.4.15/SHA256SUMS.txt) |

**Windows** · 日常使用推荐安装版，可从开始菜单启动。想免安装运行，选便携版 EXE。**Mac** · 请下载 Apple Silicon 预览版 ZIP，按[首次打开指南](#在-mac-上安装和首次打开)完成安装。GitHub 的 **Latest** 指向 Windows 正式版。

## 平台对比

| 功能 | Windows x64 | macOS 13 及以上 · Apple Silicon |
|---|---|---|
| 快速查看 | 托盘圆环显示额度，悬停查看摘要 | 菜单栏每 5 秒轮播工具图标和额度百分比 |
| 额度来源 | [10 家](#支持的供应商)，包括 Claude Code、Codex 和 Cursor | 4 家，分别为 Codex、Kimi Code、Grok 和 Antigravity |
| CLI 识别范围 | 内置 18 款工具 | 识别 15 个命令名，多个命令可能对应同一工具 |
| 外观 | 极简玻璃、浅色玻璃、Phantom 漫画风 | 跟随系统切换深浅色 |
| 界面语言 | 10 种 | 10 种 |

**首次启动前** · TokenTray 可使用已有登录凭据联网查询额度。如需限制查询，请先查看 [Windows 设置](#隐私与设置)或 [Mac 设置](macos/README.md#what-runs-on-your-mac)。

## macOS 菜单栏

**菜单栏**　每 5 秒切换一次，自动跳过没有有效额度百分比的工具。图标和数字同步淡入淡出，百分比统一保留一位小数，小数点对齐。

**额度显示**　把鼠标悬停在菜单栏百分比上，即可查看上次更新时间。所有读数都过期时，上次的百分比会变灰，仍可点击打开面板。获取新读数后恢复正常显示。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="macos/quotas.png">
    <img width="45%" alt="Mac 菜单栏中显示模拟的额度和重置时间" src="macos/quotas-light.png">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="macos/cli.png">
    <img width="45%" alt="Mac CLI 管理页中显示已安装的工具与工具库" src="macos/cli-light.png">
  </picture><br>
  <sub>Mac 英文界面 · 额度为示例数据，版本状态仅供演示</sub>
</p>

- **剩余额度**　从首次启动起，TokenTray 使用已有登录状态联网查询额度。Codex、Kimi Code 和 Grok 支持 HTTPS 直连，Antigravity 可复用已运行的本地服务。四者均可回退到 CLI。可在「••• → 显示 CLI」逐项关闭。[首次启动前关闭联网查询](macos/README.md#what-runs-on-your-mac)
- **CLI 管理** 首次打开会检查版本。可切换已安装列表与工具库，按工具选择自动、仅通知、手动或锁定版本。命令名可能指向同一个程序。
- **应用更新与 CLI 更新分别设置**。取消勾选「••• → 自动检查 TokenTray 更新」，即可仅保留手动检查。[首次启动前关闭及通知设置](macos/README.md#简体中文) · [可选的 CLI 后台检查](macos/README.md#optional-background-checks)

### 在 Mac 上安装和首次打开

此预览版适用于 Apple Silicon，使用临时签名，未经 Apple 公证。请先确认下载来源可信。

1. 从[同一版 TokenTray 的发布页](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15)下载 **arm64 ZIP** 和 **SHA256SUMS.txt**。在「终端」中进入存放这两个文件的文件夹，运行 `shasum -a 256 -c SHA256SUMS.txt`，确认 ZIP 文件名后显示 **OK**。
2. 如已安装旧版，请先退出。在「访达」中双击 ZIP 解压，将 **TokenTray.app** 拖入「应用程序」，再从那里双击打开。
3. 如果系统提示无法验证开发者，或无法检查 App 是否含有恶意软件，请先关闭提示，保留应用。打开 **苹果菜单  → 系统设置 → 隐私与安全性**，向下滚动到「安全性」，找到 **TokenTray**，点按 **「仍要打开」**。按提示验证身份，再点按「打开」。
4. 打开后，点击屏幕顶部**菜单栏**中的额度图标即可使用。程序坞中不会显示图标。

**找不到「仍要打开」？** 再双击一次应用，然后在约一小时内返回上述设置。如果 Mac 由单位管理，请联系管理员。无需关闭系统安全功能。

**如果校验失败、应用已损坏，或系统提示检测到恶意软件或应用将损坏电脑，请停止安装，不要强行打开。** [查看 Apple 官方说明](https://support.apple.com/zh-cn/102445)

首次启动跟随系统语言。部署目标为 macOS 13。也可以[从源码构建](macos/README.md#build-and-verify)。

[Mac 安装与构建完整指南](macos/README.md)

<details>
<summary>Mac 更新提醒与旧版升级</summary>

**正在使用 0.4.3 至 0.4.14？** 点开 **••• → 检查 TokenTray 更新… → 下载并重启**。如果面板挡住更新窗口，或你使用的是 0.4.2 及更早版本，请按上方步骤手动安装 ZIP。

**更新提醒**　TokenTray 启动时检查 GitHub，运行期间约每 12 小时再检查一次。发现 Mac 新版（含预览版）后，**•••** 菜单会显示版本号。允许 macOS 通知后，每个版本只提醒一次。点击通知可以查看更新，确认后才会下载并重启。

</details>

<details>
<summary>Mac 外观与语言设置</summary>

**0.4.15 新功能**　点开「••• → GitHub 项目主页」即可访问仓库。首次打开面板满 7 天且累计主动打开至少 20 次后，额度页底部可能显示一条 Star 邀请。点击 × 或邀请链接后不再提示。若忽略，至少 60 天后最多再显示一次。计数仅保存在本机。

**十种界面语言**　从「••• → 语言 / Language」选择简体中文、繁体中文、英语、日语、韩语、德语、法语、西班牙语、巴西葡语或俄语。切换立即生效，重启保留选择。启动或重新选择「跟随系统」时读取第一首选语言，未支持的语言回退到英语。

</details>

## Windows 系统托盘

Windows 版采用 Rust 和原生 Win32 开发，无需 WebView2 或 Electron。可选择安装版，也可直接运行便携版 EXE。

<p align="center">
  <img width="47%" alt="极简玻璃显示剩余额度和低额度提醒" src="docs/screenshots/glass-zh-CN.png">
  <img width="47%" alt="浅色玻璃显示已安装工具和可用更新" src="docs/screenshots/cli-light-zh-CN.png"><br>
  <sub>同一个托盘图标，两个页面 · 模拟数据，150% 缩放</sub>
</p>

**v0.2.10 新增** · 右键托盘打开「额度账户」，统一配置 MiniMax、DeepSeek 和 GLM，可复用受支持的 MiniMax CLI 登录，或自选启用 [Harness 余额插件](plugins/dsh-balance)。详见[供应商设置](#支持的供应商)。

**v0.2.8 新增** · 可从托盘菜单选择自动刷新间隔。整轮刷新期间连续点击会合并请求。Antigravity 支持时优先使用官方 [agy usage 命令](https://antigravity.google/docs/cli/commands/usage/)。

**GitHub 项目主页** · 右键托盘图标，选择「GitHub 项目主页」即可打开仓库。首次打开面板满 7 天且累计主动打开至少 20 次后，额度页底部可能显示一条 Star 邀请。点击 × 或 Star 链接后不再提示。若忽略，至少 60 天后最多再显示一次。计数仅保存在本机。

### 首次使用

**安装版** 运行 `token-tray-setup-x64.exe`，仅为当前用户安装到 `%LOCALAPPDATA%\Programs\TokenTray-Installed`，无需管理员权限。自动添加开始菜单快捷方式，可选桌面快捷方式及开机自启。请勿将便携版放入此目录。

安装后可删除安装包。开机自启默认关闭，可在首次安装时勾选，也可右键托盘图标选择 **开机自启**。

如遇同名快捷方式，安装程序会保留原件，自动使用 `TokenTray (Installed)` 或带编号的名称。卸载时会保留用户修改过的快捷方式和无法确认归属的旧链接。

两种版本共用用户配置，同一时间只能运行一个副本。切换前请在原副本中关闭开机自启并退出。若已有其他 TokenTray 自启命令，安装程序会保留它并隐藏自启选项。

**让图标常驻** · 从任务栏的隐藏图标区把 TokenTray 拖到时钟旁。安装版从 v0.2.5 起使用固定标识，方便 Windows 在后续升级时记住位置。首次切换到新图标时，可能需要重新拖出一次。

**便携版**

1. 将 [token-tray.exe](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe) 保存到固定的可写目录，例如 `%LOCALAPPDATA%\Programs\TokenTray`。无需安装或解压。
2. 双击运行，在任务栏通知区域找到 TokenTray。若没看到，请展开隐藏的图标。
3. 左键查看额度详情，右键打开 `模型供应商`，勾选要监控的工具。

**默认启用全部供应商**。程序启动后会检测本机工具和凭据，每次最多并行查询 3 家供应商。右键打开`自动刷新间隔`，可选每轮结束后等待 1、3、5（默认）、10 或 15 分钟。选择较长间隔时，查询失败或使用缓存的供应商会在 5 分钟后单独重试。缓存数据不会触发低额度提醒。需要登录时，请在相应的 CLI 或 IDE 中操作。如需在首次查询前禁用部分供应商，请先阅读[隐私与设置](#隐私与设置)。

<details>
<summary>托盘操作、主题与语言</summary>

- 悬停查看简要汇总。受 Windows 提示长度限制，部分供应商可能显示不全。
- 左键打开或收起详情卡片，点击卡片外部或按 `Esc` 也可收起。
- 右键菜单包括 `立即刷新`、`额度账户`、`自动刷新间隔`、`检查更新`、`模型供应商`、`剩余额度`、`已用额度`、`CLI 管理`、`风格: 极简玻璃`、`风格: 浅色玻璃`、`风格: Phantom 漫画风`、`语言`、`开机自启` 和 `退出`。供应商选项呈灰色表示程序未检测到该工具或凭据。

极简玻璃采用深蓝底色，浅色玻璃采用冷白底色。薄荷绿进度条显示正常额度，悬停时卡片底色随之变化。Phantom 漫画风以 Rust 绘制红、黑、白三色斜切图形，采用亚像素抗锯齿。程序根据供应商数量和额度行数自动切换舒展、紧凑和高密度三档布局。

</details>

### Windows 语言设置

<details>
<summary>选择语言或跟随 Windows</summary>

Windows 安装版和便携版支持简体中文、繁体中文、英语、日语、韩语、德语、法语、西班牙语、巴西葡萄牙语和俄语。右键托盘图标，打开「语言」即可切换，立即生效并记住选择。默认跟随当前用户的 Windows 显示语言。旧版已保存的语言优先，选择「跟随系统」即可恢复自动匹配。系统语言变更后，重启应用或重新选择「跟随系统」。

台湾、香港、澳门默认繁体中文，中国大陆和新加坡默认简体中文。葡萄牙语使用巴西葡语，未支持的语言回退英语。

安装和卸载各自读取当时的显示语言，可为本次操作另选语言，不改变主程序设置。静默操作跳过语言选择。

</details>

### CLI 管理

点击顶部的 **CLI 管理** 查看已安装工具。可更新的工具排在前面，未安装的工具在 **工具库** 中。按 `Tab` 切换页面，用滚轮或左右方向键翻页。切换页面时窗口大小保持一致。

<p align="center">
  <img width="47%" alt="极简玻璃显示后台更新任务和活动指示条" src="docs/screenshots/cli-progress-zh-CN.png">
  <img width="47%" alt="Phantom 漫画风的 CLI 管理页" src="docs/screenshots/cli-comic-zh-CN.png"><br>
  <sub>左侧正在处理第 1 项任务，右侧显示待更新工具 · 版本和额度均为示例</sub>
</p>

| 操作 | 说明 |
|---|---|
| 检查更新 | 在 CLI 页面检查工具版本。首次打开该页面也会扫描。托盘主菜单的同名命令用于升级 TokenTray 本身。 |
| 更新 / 全部更新 | 对确认有新版、来源和更新命令匹配的内置工具，直接在后台执行。至少两项符合条件时，面板才显示批量按钮。活动条表示正在处理，完成后复查版本。 |
| 每日自动更新 | 在托盘右键菜单的 **CLI 管理** 中开启。运行期间约每 24 小时检查一次，仅更新符合条件的已安装内置工具，不会安装新工具。 |
| 安装 / 检查并更新 | 首次安装、自定义命令和无法确认新版的自更新操作需要确认。无法自动处理时可查看原安装渠道。 |

<details>
<summary>18 款工具、安装渠道和隐私设置</summary>

- **npm** 支持 Gemini CLI、OpenAI Codex CLI、Claude Code、OpenCode、Qwen Code、GitHub Copilot CLI 和 Cline。程序会核对全局目录、包名和启动脚本，跳过 Codex 桌面版内置程序。OpenCode 1.x 和 2.x 沿用各自的包。
- [MiniMax CLI](https://github.com/MiniMax-AI/cli)（`mmx` / `mmx-cli`）、[MiniMax Code](https://github.com/MiniMax-AI/minimax-code/blob/main/docs/installation.md)（`mcode` / `@minimax-ai/code`）和 [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/apps/cli/README.md)（`dsh` / `@deepseek-ai/dsh`）使用 npm 官方 `latest`，可能包含候选版。程序核对 Windows 的 `.cmd`、包名和入口文件，读取本地包版本。仅匹配 npm 全局目录和清单、且使用公共 npm 源的安装支持手动更新及自愿开启的每日更新。更新锁定所查版本，完成后再核验。私有前缀仅查版本，临时 npx、同名程序和桌面版不等于已安装这些 npm 工具。
- [智谱 ZCode](https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/01-quickstart.md) 仅查本地版本。程序在 PATH 查找 `zcode`、`zcode-windows-x64`、`zcode-windows-arm64` 的 EXE 或指向官方入口的 CMD/BAT，用 `--version` 和 `--help` 核验。桌面版发布号不能代表 CLI，暂不比较上游或代为升级。智谱的 `coding-helper` 是另一款配置助手。
- 同名命令、包名或 ID 的旧自定义定义优先，仍限手动操作。要使用内置管理，请先备份再移除对应自定义项。CLI 管理与额度查询独立，使用其他编程工具调用模型不会自动添加对应 CLI。
- **Python** 工具 Aider 和 Kimi CLI 需能识别对应的 pip、pipx 或 uv 环境。
- **原生安装** 包括 Antigravity CLI、Cursor Agent、Goose 和 Grok Build。部分 Claude Code、OpenCode 和 Copilot 安装也提供自更新命令。具体能力取决于本机版本和安装渠道。Gemini API CLI 可检查版本，需手动升级。
- 版本查询会运行本机命令，按需访问 npm、PyPI、GitHub 和供应商服务。Cursor Agent 的版本号取自 Windows 安装脚本，程序不会执行该脚本。请仅使用可信的 PATH、工具配置和软件源。第三方工具的更新不适用 TokenTray 自身的回退机制。
- 每日更新设置保存在 `%APPDATA%\token-tray\cli.json`。手动扫描只读载入 `%USERPROFILE%\.aicli-manager\config.json` 中的禁用列表和兼容的自定义工具。独立版 AI CLI Manager 运行时，每日更新会暂停。切换到合并版前，请退出独立版并按需关闭其自启。

</details>

### 切换额度显示方式

右键托盘图标，选择 **剩余额度**（默认）或 **已用额度**。卡片、进度条、托盘圆环、悬停提示和通知会同步切换。选择会自动保存，重启后继续生效。

例如，剩余 9.8% 切换后显示已用 90.2%。颜色和提醒始终按实际剩余额度判断。Codex 积分仍显示余额，无限额度保持原样。

<details>
<summary>查看极简玻璃的已用额度和 Phantom 漫画风的剩余额度</summary>

<p align="center">
  <img width="47%" alt="极简玻璃显示已用额度" src="docs/screenshots/used-glass-zh-CN.png">
  <img width="47%" alt="Phantom 漫画风显示剩余额度" src="docs/screenshots/phantom-comic-zh-CN.png">
</p>

<p align="center">
  <img width="47%" alt="浅色玻璃剩余额度" src="docs/screenshots/light-glass-zh-CN.png">
  <img width="47%" alt="Phantom 漫画风已用额度" src="docs/screenshots/used-phantom-comic-zh-CN.png"><br>
  <sub>同一组示例数据，剩余 9.8% 对应已用 90.2%</sub>
</p>

</details>

弹窗会按打开时所在显示器的缩放比例调整布局。托盘图标也会适配 Windows 的显示缩放。

### 低额度提醒

当任一有效额度低于 **10%** 时，托盘圆环右下方会出现提示点。悬停可查看偏低的项目。两款玻璃主题用橙色标出剩余 5% 至不足 10% 的额度，低于 **5%** 时变为红色。周额度偏低时，周读数会单独加下划线。Phantom 漫画风使用斜切色块。Codex 积分、无限额度和过期缓存不触发提醒。

同一轮新增的提醒会合并为一条静音 Windows 通知，点击即可查看详情。程序运行期间，同一家供应商的额度持续偏低时不会重复通知。恢复到 10% 或以上后，再次跌破才会重新提醒。即使系统关闭通知，仍可在托盘和详情卡片中查看警告。

DeepSeek 按币种分别提醒，默认低于 **10 CNY** 或 **1 USD**，或接口报告余额不足时触发。若接口未返回币种和金额，只显示不可用，不复用上次余额。每个币种恢复后才会再次提醒。余额不随已用或剩余视图切换，也不计入托盘百分比。

### 支持的供应商

即使没有密钥或 CLI，右键托盘仍能打开**额度账户**。选定来源和与登录账号一致的站点，逐行保存。保存后会请求刷新已启用的供应商。「立即刷新」只使用已保存的设置。若显示已禁用，请在「模型供应商」中启用。

- **密钥**模式需要输入新密钥。Windows DPAPI 按当前用户加密，保存在 `%LOCALAPPDATA%\token-tray\<供应商>.dpapi`，界面不回显已存密钥。保存其他来源会替换这条记录。「清除」删除该记录并恢复自动选择，旧环境变量和明文文件仍可生效。卸载保留用户配置，如需删除请先清除。
- **自动**优先使用下表环境变量和旧文件。MiniMax 已明确配置但无效时不会改用 CLI。「环境 / 文件」只用旧来源。未配置套餐密钥及文件时，自动模式可使用 `MINIMAX_REGION=cn|global` 或对应的官方 `MINIMAX_BASE_URL`。未指定区域或二者冲突时，请选择 **mmx** 并指定正确站点。CLI 自行认证，支持通过本机绝对路径 `MMX_CONFIG_DIR` 选择其配置目录。
- 程序核验 `%APPDATA%\npm` 或标准 Node 目录下 [mmx-cli 1.0.31](https://github.com/MiniMax-AI/cli/blob/main/src/commands/quota/show.ts) 的 npm 入口摘要。请使用可信的 Node.js 标准安装（Program Files 或 LocalAppData 的 Programs 目录）和包依赖。自动模式跳过未支持版本。每日更新跳过 mmx-cli 1.0.31，手动或批量升级前会提示影响。升级后或使用自定义路径时，请选择「密钥」、对应站点并填写套餐密钥。每轮至多调用一次 `mmx quota show --output json`，固定区域和官方地址，无交互，限时 12 秒，两个输出流各限 256 KiB。未登录请另行运行 `mmx auth login`。CLI 自行管理登录和续期。优先采用明确的剩余百分比，兼容旧计数。无限显示 ∞，缺失窗口省略。按量余额采用账号的提醒开关和阈值，不推断币种。
- **DSH** 需要运行兼容的 Harness Host 并单独授权[可选插件](plugins/dsh-balance)。充值余额沿用上述分币种提醒，赠送余额单列。DSH 和 mmx 都不复用上次余额。DeepSeek API 可直接选「密钥」。尚未确认 mcode、dsh 或 ZCode 有受支持的独立额度导出命令。GLM 可选「密钥」并指定 `open.bigmodel.cn` 或 `api.z.ai`，也可使用下表的旧来源。程序不读取 ZCode 私有登录文件。

实际显示的项目取决于套餐和接口返回值。缓存或本地记录可能有延迟。

| 供应商 | 可查看的额度 |
| --- | --- |
| **Antigravity** | 自带与第三方模型分行显示，各含 5 小时和周额度 |
| **Claude Code** | 5 小时和周额度 |
| **Codex (OpenAI)** | 5 小时和周额度，在线查询还可显示剩余积分 |
| **Cursor** | 套餐和 API 额度 |
| **GitHub Copilot** | 高级请求、聊天和补全（仅显示有限额的项目） |
| **DeepSeek API** | 官方 API 总余额，分列 CNY 和 USD，不代表周期套餐额度 |
| **MiniMax M Plan / Token Plan** | 通用池的 5 小时及每周剩余比例 |
| **GLM / 智谱** | 5 小时和周额度，或当前额度 |
| **Grok (xAI)** | 当前计费周期额度 |
| **WorkBuddy** | 最近一次本地会话的剩余上下文空间 |

<details>
<summary>本地凭据路径、环境变量与 GLM 配置</summary>

`~` 表示 `%USERPROFILE%`。

| 供应商 | 本地来源 |
| --- | --- |
| **Antigravity** | `~\.gemini\antigravity*\daemon\hub_*.json`<br>`agy.exe` |
| **Claude Code** | `~\.claude\.credentials.json`<br>`~\.claude\credentials.json` |
| **Codex (OpenAI)** | `~\.codex\auth.json`<br>`~\.codex\state_5.sqlite` |
| **Cursor** | `%APPDATA%\Cursor\User\globalStorage\state.vscdb`<br>`%APPDATA%\Cursor\Local State` |
| **GitHub Copilot** | `GH_TOKEN`<br>`GITHUB_TOKEN`<br>`%APPDATA%\GitHub CLI\hosts.yml`<br>`~\.config\gh\hosts.yml`<br>`github-copilot` |
| **DeepSeek API** | `DEEPSEEK_API_KEY`<br>`%APPDATA%\token-tray\deepseek.json` |
| **MiniMax M Plan / Token Plan** | `MINIMAX_PLAN_KEY` + `MINIMAX_BASE_URL`<br>`%APPDATA%\token-tray\minimax.json` |
| **GLM / 智谱** | `GLM_API_KEY`<br>`ZHIPUAI_API_KEY`<br>`ZAI_API_KEY`<br>`%APPDATA%\token-tray\glm.json`<br>`%APPDATA%\codenotch\glm.json`<br>`~\.claude\settings.json` |
| **Grok (xAI)** | `~\.grok\auth.json` |
| **WorkBuddy** | `~\.workbuddy\workbuddy.db` |

- **Antigravity** 优先使用本地 CSRF 令牌访问 `127.0.0.1` 上的语言服务。仅此回环请求跳过代理和证书检查。本地桥接不可用时，程序会依次在 `%LOCALAPPDATA%\agy\bin`、`~\.gemini\bin` 和 `PATH` 中的绝对路径查找 agy。每次启动后对同一版本的可执行文件用 `agy --help` 检查一次，支持时运行 `agy usage`，认证由 CLI 处理。旧版或输出格式不兼容时回退到 `agy.exe --sandbox --print-timeout 30s --print /usage`。请确保 CLI 来源可信。
- **Codex** 可通过数据库定位最近最多 8 个未归档会话的日志，依次读取各文件末尾最多 256 KiB，找到额度数据后停止。
- **Copilot** 还会检查 `%LOCALAPPDATA%\github-copilot` 和 `~\.config\github-copilot` 下的 `hosts.json` 和 `apps.json`。程序直接读文件，不调用 `gh`。
- **DeepSeek** 通过 [官方余额接口](https://api-docs.deepseek.com/zh-cn/api/get-user-balance/) 查询 `total_balance`，含赠送和充值余额。环境变量优先，也可在上表文件中填 `{"api_key":"YOUR_KEY"}`。如设置 `DEEPSEEK_BASE_URL` 或文件的 `base_url`，仅接受 `https://api.deepseek.com` 站点。
- **MiniMax** 使用 [国内套餐接口](https://platform.minimax.cn/docs/m-plan/usage-rules)或[海外套餐接口](https://platform.minimax.io/docs/m-plan/usage-rules) `/backend/account/token_plan/remains_percent`。使用专用套餐密钥，须明确指定国内 `https://api.minimax.cn` 或海外 `https://api.minimax.io`。环境变量优先，或在上表文件中填 `{"api_key":"YOUR_PLAN_KEY","base_url":"https://api.minimax.cn"}`。该直连接口不接受 OAuth 或按量付费的 `sk-api-` 密钥。读取 general 池的已用百分比并计算剩余额度，不累加模型计数。
- 仅使用与账号匹配的站点，程序不会向另一站重试。JSON 文件是明文，请限制访问权限，勿将密钥放入仓库或截图。
- **GLM** 按表中顺序查找凭据。`GLM_API_KEY` 默认使用 Z.ai，国内请同时设置 `GLM_BASE_URL=https://open.bigmodel.cn`。也可单独用国内的 `ZHIPUAI_API_KEY` 或海外的 `ZAI_API_KEY`。使用 `glm.json` 时填写 `api_key`，可选填 `base_url`（默认 `https://api.z.ai`，智谱国内平台请填 `https://open.bigmodel.cn`）。仅接受 `z.ai`、`bigmodel.cn` 或其子域名的 HTTPS 地址，最终只访问对应的固定接口。使用 Claude 配置时，`env` 下需有匹配的 `ANTHROPIC_BASE_URL`，以及 `ANTHROPIC_AUTH_TOKEN` 或 `ANTHROPIC_API_KEY`。

</details>

### 隐私与设置

TokenTray 不修改旧凭据文件。直连查询通过 WinHTTP 向相应供应商发送认证信息，必要时包含账号标识。直连额度查询不会跟随 HTTP 重定向。外部 CLI 和 Harness 自行管理网络请求和登录文件。WorkBuddy 仅读取本地数据。部分服务使用内部接口，可能随时变化。外部 Antigravity CLI 自行管理网络和文件访问。

主题、语言、自动刷新间隔（`refresh_minutes`）、额度显示方式和已禁用的供应商保存在 `%APPDATA%\token-tray\config.json`。开机自启由注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 单独控制。如需在首次查询前禁用部分供应商，可预先创建配置文件，例如写入 `{"disabled_providers":["copilot","glm"]}`。关闭供应商会停止后续轮询，已发出的请求仍可能完成。请勿在 Issue 或提交中附带凭据文件和会话日志。

如发现安全问题，请按[安全政策](SECURITY.md#安全漏洞报告)私下报告，避免在公开 Issue 中披露敏感信息。

### TokenTray 升级与回退

启动时和运行期间约每 24 小时查询 GitHub Latest，与 CLI 更新相互独立。后台检查失败不弹窗。每个副本在 `%LOCALAPPDATA%\TokenTray` 记录上次提醒的版本。取消后同一版本不再自动提示，可右键选择 **检查更新** 重试，包括补做安装版迁移。只有确认后才下载。

<details>
<summary>从 v0.2.3 或更早版本升级</summary>

**从 v0.2.3 或更早版本升级？** 安装版可退出后直接运行一次[最新版安装包](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray-setup-x64.exe)。也可右键托盘选择 **检查更新**。旧更新器只替换 EXE，安装版重启后还会询问一次，确认后同步卸载程序和系统安装记录。便携版只需第一次确认。

</details>

<details>
<summary>安装版校验、回退与卸载</summary>

**安装版** · 程序路径、当前用户的卸载登记和卸载文件必须一致，归属不明时停止更新。程序用同一标签的 `SHA256SUMS-setup.txt`、GitHub 文件大小和 SHA-256 摘要校验 `token-tray-setup-x64.exe`。辅助进程等待程序退出，将主程序、卸载文件和登记信息备份至 `%LOCALAPPDATA%\TokenTray-update-*`，静默覆盖安装，再按发布摘要核验主程序，检查安装记录和卸载数据，等待新版托盘启动。保留配置、自启和快捷方式。

安装、校验或重启失败时，辅助进程会尝试恢复文件和登记信息。请保留报错所示目录，退出所有副本，解除文件占用后重新运行官方完整安装包。只替换 EXE 无法修复完整安装。用 `Get-FileHash .\token-tray-setup-x64.exe -Algorithm SHA256` 核对 `SHA256SUMS-setup.txt`。退出后可在 Windows “设置 → 应用 → 已安装的应用”卸载。卸载保留用户配置、更新备份和其他副本。

</details>

**便携版** · 只下载 `token-tray.exe` 和 `SHA256SUMS.txt`，校验后原位替换并重启。

<details>
<summary>便携版校验、自动回退与备份</summary>

- 更新器核对 GitHub 发布附件的大小、SHA-256 摘要及 `SHA256SUMS.txt`，并在启动前重新校验落盘文件。缺少校验信息或校验失败时停止安装。
- 旧进程等待新版托盘就绪。新版无法启动、12 秒内未就绪或就绪后 600 毫秒内退出时，程序会尝试恢复旧文件。若恢复受阻，请按提示手动恢复。启动检查结束后的故障需要手动回退。
- 成功后同目录保留一份带版本号的备份，例如 `token-tray.previous-0.1.0-1234abcd.exe`。每次升级单独保存，确认新版稳定后可清理不再需要的备份。

**更新来源**由构建时确定。发布工作流自动写入当前 GitHub 仓库的公开 HTTPS 地址。若手动构建，可在 `Cargo.toml` 的 `[package]` 下设置 `repository`（格式为 `https://github.com/OWNER/REPO`）。本地构建未配置时仅提示，不发送更新请求。

</details>

<details>
<summary>手动升级便携版</summary>

1. 从本仓库的 **Releases** 下载新版本的 `token-tray.exe` 和 `SHA256SUMS.txt` 到临时目录。在该目录运行 `Get-FileHash .\token-tray.exe -Algorithm SHA256`，核对校验值。一旦不匹配，请停止升级。
2. 右键选择 `退出`，等程序完全关闭。将旧文件改名为 `token-tray.previous.exe`，把新文件放到原来的路径，保持文件名为 `token-tray.exe`。
3. 启动新版，确认菜单版本号和设置。原路径升级可沿用开机自启项。如需移动便携版，请先在原位置关闭自启，移动后再重新开启。

设置保存在程序目录之外，升级时无需复制凭据。回退时先退出新版，再将备份恢复为原文件名。若发布说明提及配置格式变化，升级前请另行备份 `%APPDATA%\token-tray\config.json`（如存在）。

</details>

### 从源码构建

TokenTray 使用 Rust 和原生 Win32、GDI、DWM 编写。Windows x64 版为单个可执行文件，体积小于 1 MiB。

<details>
<summary>在 Windows 上构建、打包与测试</summary>

使用 Windows x64 稳定版 Rust 工具链，已验证 `x86_64-pc-windows-gnu`。如果同一路径下的程序正在运行，请先退出再构建。

Windows 构建使用 .NET Framework 的 `cvtres.exe` 嵌入程序图标，无需安装 Windows SDK。若没有 `cvtres.exe`，则使用 `windres`。

```powershell
cargo fetch --locked --target x86_64-pc-windows-gnu
$env:RUSTFLAGS = "-D warnings"
cargo check --offline --locked
cargo test --offline --locked
cargo build --release --offline --locked
```

运行 `./packaging/package.ps1` 会下载并校验 Inno Setup 6.7.3，在 `target\release` 生成安装包和两份独立的校验文件。运行 `./packaging/test.ps1` 可隔离测试安装与卸载。便携版沿用单条记录的 `SHA256SUMS.txt`，兼容旧更新器。

本地构建可能嵌入用户路径。分发请使用发布工作流。推送与包版本匹配的标签后，工作流会创建草稿并核对两个 EXE、两份校验文件、许可证和依赖声明共六个附件的 SHA-256。人工核对后再发布。

运行 `python .github/check-languages.py` 检查 [Windows 语言资源](src/i18n/README.md)。打包后运行 `./packaging/test-languages.ps1`，使用隔离的测试标识验证十语安装和卸载。[Windows CI](.github/workflows/windows-ci.yml) 支持分支推送、拉取请求和手动触发，仓库权限只读。测试产物包含两个 x64 可执行文件、各自的校验文件和许可声明。

</details>

## 贡献者

<a href="https://github.com/vvv-prog"><img src="https://avatars.githubusercontent.com/u/256026992?v=4&amp;s=96" width="48" height="48" alt="vvv-prog" align="middle"></a> &nbsp; **[@vvv-prog](https://github.com/vvv-prog)** · 维护者

感谢每一位为 TokenTray 编写代码、参与测试、完善文档或反馈问题的朋友。

[提交记录](https://github.com/vvv-prog/token-tray/commits/main/) · [GitHub 贡献者统计](https://github.com/vvv-prog/token-tray/graphs/contributors)

## 致谢与许可

供应商检测和额度查询参考了 [Codenotch](https://github.com/vinzdg/codenotch)，极简玻璃主题的布局与动效参考了 [Oil UI](https://github.com/oil-oil/oil-ui)。TokenTray 是独立项目。各产品名称归相应权利人所有，提及这些名称不代表获得官方背书。

TokenTray 采用 [MIT + NO CLAUDE License](LICENSE)（`MITNC-1.0`），以源码可用的方式发布。第 2 条将 Anthropic 及该条定义的其他主体排除在授权范围之外。独立用户仍可使用 Claude Code 额度监控功能。再分发时须保留规定的声明和排除条款。第三方依赖沿用各自的许可证，详见 [Windows 声明](THIRD-PARTY-NOTICES.txt) 和 [Mac 声明](macos/THIRD-PARTY-NOTICES.txt)。两份许可文件均嵌入 EXE。升级依赖后，请使用 PowerShell 7 运行 `./.github/notices.ps1 -Write`，核对并提交更新后的声明。
