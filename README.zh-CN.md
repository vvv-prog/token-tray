<h1 align="center">TokenTray</h1>

<p align="center">
  <strong>轻量的 Windows 托盘工具，集中查看 AI 编程工具的已用额度、剩余额度和重置时间。</strong><br>
  支持 8 家供应商 · 单文件免安装 · v0.1.3 649.5 KiB
</p>

<p align="center">
  <a href="https://github.com/vvv-prog/token-tray/releases/latest"><img alt="最新正式版" src="https://img.shields.io/github/v/release/vvv-prog/token-tray?style=flat-square&amp;color=2463b4&amp;cacheSeconds=300"></a>
  <a href="https://github.com/vvv-prog/token-tray/releases"><img alt="总下载次数" src="https://img.shields.io/github/downloads/vvv-prog/token-tray/total?label=downloads&amp;style=flat-square&amp;color=2da44e"></a>
  <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat-square">
  <a href="LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/license-MITNC--1.0-805AD5?style=flat-square"></a>
</p>

<p align="center">
  <strong><a href="https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe">↓ 下载 token-tray.exe（Windows x64）</a></strong><br>
  <a href="https://github.com/vvv-prog/token-tray/releases/latest/download/SHA256SUMS.txt">SHA-256</a> ·
  <a href="https://github.com/vvv-prog/token-tray/releases">所有版本</a> ·
  <a href="README.md">English</a>
</p>

<p align="center">
  <img width="47%" alt="极简玻璃主题用杏色标出偏低的额度" src="docs/screenshots/glass-zh-CN.png">
  <img width="47%" alt="Phantom 漫画风显示已用 90.2%" src="docs/screenshots/used-phantom-comic-zh-CN.png"><br>
  <sub>同一组模拟数据，150% 缩放 · 左侧极简玻璃显示剩余 9.8%，右侧 Phantom 漫画风显示已用 90.2%</sub>
</p>

已在使用 TokenTray？右键托盘图标，选择 **检查更新**，确认后即可升级到 [v0.1.3](https://github.com/vvv-prog/token-tray/releases/tag/v0.1.3)。

## 为什么用 TokenTray

在 Claude Code、Codex 和 Cursor 之间切换时，点一下托盘图标，就能看哪个工具还有额度、多久后重置，省去逐个打开用量页面的麻烦。

- **集中查看**　同一张卡片显示多家工具的用量。根据供应商提供的数据，还能查看 5 小时和每周额度、Codex 剩余积分等。
- **轻量免安装**　用 Rust 和原生 Win32 绘制界面，无需 WebView2 或 Electron。下载一个 EXE 即可运行，平时收在系统托盘里。
- **沿用本机登录**　自动识别支持的 CLI 和 IDE 凭据，定期刷新额度。右键即可关闭不需要的供应商。

## 首次使用

1. 将 [token-tray.exe](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe) 保存到固定的可写目录，例如 `%LOCALAPPDATA%\Programs\TokenTray`。无需安装或解压。
2. 双击运行，在任务栏通知区域找到 TokenTray。若没看到，请展开隐藏的图标。
3. 左键查看额度详情，右键打开 `模型供应商`，勾选要监控的工具。

**默认启用全部供应商**。程序启动后会检测本机工具和凭据，并行查询已检测到的供应商。每轮查询结束后等待 5 分钟再刷新。需要登录时，请在相应的 CLI 或 IDE 中操作。 如需在首次查询前禁用部分供应商，请先阅读[隐私与设置](#隐私与设置)。

<details>
<summary>托盘操作、主题与语言</summary>

- 悬停查看简要汇总。受 Windows 提示长度限制，部分供应商可能显示不全。
- 左键打开或收起详情卡片，点击卡片外部或按 `Esc` 也可收起。
- 右键菜单包括 `立即刷新`、`检查更新`、`模型供应商`、`剩余额度`、`已用额度`、`风格: 极简玻璃`、`风格: Phantom 漫画风`、`中文`、`English`、`开机自启` 和 `退出`。供应商选项呈灰色表示程序未检测到该工具或凭据。

极简玻璃采用半透明深色面板。Phantom 漫画风以 Rust 绘制红、黑、白三色斜切图形，采用亚像素抗锯齿。程序根据供应商数量和额度行数自动切换舒展、紧凑和高密度三档布局。首次启动时，若 Windows 用户界面语言为中文则默认显示中文，否则显示英文。实际透明效果取决于 Windows 桌面设置。

</details>

## 切换额度显示方式

右键托盘图标，选择 **剩余额度**（默认）或 **已用额度**。卡片、进度条、托盘圆环、悬停提示和通知会同步切换。选择会自动保存，重启后继续生效。

例如，剩余 9.8% 切换后显示已用 90.2%。颜色和提醒始终按实际剩余额度判断。Codex 积分仍显示余额，无限额度保持原样。

<details>
<summary>查看极简玻璃的已用额度和 Phantom 漫画风的剩余额度</summary>

<p align="center">
  <img width="47%" alt="极简玻璃显示已用额度" src="docs/screenshots/used-glass-zh-CN.png">
  <img width="47%" alt="Phantom 漫画风显示剩余额度" src="docs/screenshots/phantom-comic-zh-CN.png">
</p>

</details>

弹窗会按打开时所在显示器的缩放比例调整布局。托盘图标也会适配 Windows 的显示缩放。

## 低额度提醒

当任一额度的最新读数低于 **10%** 时，托盘图标的圆环右上方会出现一枚暖橙色圆点，悬停可查看偏低的项目。极简玻璃用杏色突出偏低的主额度，Phantom 漫画风用斜切色块标记。周额度与主额度同排时，周额度偏低会单独加下划线。5 小时额度和周额度分别判断，积分、无限额度和过期缓存不触发提醒。

同一轮新增的提醒会合并为一条静音 Windows 通知，点击即可查看详情。程序运行期间，同一家供应商的额度持续偏低时不会重复通知。恢复到 10% 或以上后，再次跌破才会重新提醒。即使系统关闭通知，仍可在托盘和详情卡片中查看警告。

## 支持的供应商

实际显示的项目取决于套餐和接口返回值。缓存或本地记录可能有延迟。

| 供应商 | 可查看的额度 |
| --- | --- |
| **Antigravity** | 自带与第三方模型分行显示，各含 5 小时和周额度 |
| **Claude Code** | 5 小时和周额度 |
| **Codex (OpenAI)** | 5 小时和周额度，在线查询还可显示剩余积分 |
| **Cursor** | 套餐和 API 额度 |
| **GitHub Copilot** | 高级请求、聊天和补全（仅显示有限额的项目） |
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
| **GLM / 智谱** | `GLM_API_KEY`<br>`%APPDATA%\token-tray\glm.json`<br>`%APPDATA%\codenotch\glm.json`<br>`~\.claude\settings.json` |
| **Grok (xAI)** | `~\.grok\auth.json` |
| **WorkBuddy** | `~\.workbuddy\workbuddy.db` |

- **Antigravity** 优先使用本地 CSRF 令牌访问 `127.0.0.1` 上的语言服务。仅此回环请求跳过代理和证书检查。必要时会依次在 `%LOCALAPPDATA%\agy\bin`、`~\.gemini\bin` 和 `PATH` 中的绝对路径查找并运行 `agy.exe --sandbox --print-timeout 30s --print /usage`。请确保 CLI 来源可信。
- **Codex** 可通过数据库定位最近最多 8 个未归档会话的日志，依次读取各文件末尾最多 256 KiB，找到额度数据后停止。
- **Copilot** 还会检查 `%LOCALAPPDATA%\github-copilot` 和 `~\.config\github-copilot` 下的 `hosts.json` 和 `apps.json`。程序直接读文件，不调用 `gh`。
- **GLM** 按表中顺序查找凭据。`GLM_API_KEY` 默认使用 Z.ai。使用 `glm.json` 时填写 `api_key`，可选填 `base_url`（默认 `https://api.z.ai`，智谱国内平台请填 `https://open.bigmodel.cn`）。仅接受 `z.ai`、`bigmodel.cn` 或其子域名的 HTTPS 地址，最终只访问对应的固定接口。使用 Claude 配置时，`env` 下需有匹配的 `ANTHROPIC_BASE_URL`，以及 `ANTHROPIC_AUTH_TOKEN` 或 `ANTHROPIC_API_KEY`。

</details>

## 隐私与设置

TokenTray 只读取本机凭据，不修改凭据文件。在线查询通过 WinHTTP 向相应供应商发送认证信息，必要时包含账号标识。额度查询不会跟随 HTTP 重定向。WorkBuddy 仅读取本地数据。部分服务使用内部接口，可能随时变化。外部 Antigravity CLI 自行管理网络和文件访问。

主题、语言、额度显示方式和已禁用的供应商保存在 `%APPDATA%\token-tray\config.json`。开机自启由注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 单独控制。如需在首次查询前禁用部分供应商，可预先创建配置文件，例如写入 `{"disabled_providers":["copilot","glm"]}`。关闭供应商会停止后续轮询，已发出的请求仍可能完成。请勿在 Issue 或提交中附带凭据文件和会话日志。

如发现安全问题，请按[安全政策](SECURITY.md#安全漏洞报告)私下报告，避免在公开 Issue 中披露敏感信息。

## 升级与回退

右键选择 **检查更新**。若发现更高的正式版本，确认一次即可下载、校验、原位替换并自动重启。程序不会定时检查更新。

<details>
<summary>校验、自动回退与备份</summary>

- 更新器核对 GitHub 发布附件的大小、SHA-256 摘要及 `SHA256SUMS.txt`，并在启动前重新校验落盘文件。缺少校验信息或校验失败时停止安装。
- 旧进程等待新版托盘就绪。新版无法启动、12 秒内未就绪或就绪后 600 毫秒内退出时，程序会尝试恢复旧文件。若恢复受阻，请按提示手动恢复。启动检查结束后的故障需要手动回退。
- 成功后同目录保留一份带版本号的备份，例如 `token-tray.previous-0.1.0-1234abcd.exe`。每次升级单独保存，确认新版稳定后可清理不再需要的备份。

**更新来源**由构建时确定。发布工作流自动写入当前 GitHub 仓库的公开 HTTPS 地址。若手动构建，可在 `Cargo.toml` 的 `[package]` 下设置 `repository`（格式为 `https://github.com/OWNER/REPO`）。本地构建未配置时仅提示，不发送更新请求。

</details>

<details>
<summary>手动升级</summary>

1. 从本仓库的 **Releases** 下载新版本的 `token-tray.exe` 和 `SHA256SUMS.txt` 到临时目录。在该目录运行 `Get-FileHash .\token-tray.exe -Algorithm SHA256`，核对校验值。一旦不匹配，请停止升级。
2. 右键选择 `退出`，等程序完全关闭。将旧文件改名为 `token-tray.previous.exe`，把新文件放到原来的路径，保持文件名为 `token-tray.exe`。
3. 启动新版，确认菜单版本号和设置。原路径升级可沿用开机自启项。若移动了程序且原先启用了自启，请在新版中关闭再重新开启 `开机自启`。

设置保存在程序目录之外，升级时无需复制凭据。回退时先退出新版，再将备份恢复为原文件名。若发布说明提及配置格式变化，升级前请另行备份 `%APPDATA%\token-tray\config.json`（如存在）。

</details>

## 从源码构建

TokenTray 使用 Rust 和原生 Win32、GDI、DWM 编写。v0.1.3 的 x64 可执行文件为 649.5 KiB。

使用 Windows x64 稳定版 Rust 工具链，已验证 `x86_64-pc-windows-gnu`。如果同一路径下的程序正在运行，请先退出再构建。

```powershell
cargo fetch --locked --target x86_64-pc-windows-gnu
$env:RUSTFLAGS = "-D warnings"
cargo check --offline --locked
cargo test --offline --locked
cargo build --release --offline --locked
```

本地构建可能嵌入用户目录路径，建议使用带路径映射的发布工作流分发程序。输出文件为 `target\release\token-tray.exe`。推送与包版本一致的标签（如 `v0.1.3`）后，GitHub Actions 会创建 Release 草稿，附上程序、SHA-256 校验值、许可证及依赖声明。工作流会比对四个附件的 SHA-256。确认工作流成功并核对草稿后，再手动发布正式版。

## 贡献者

<a href="https://github.com/vvv-prog"><img src="https://avatars.githubusercontent.com/u/256026992?v=4&amp;s=96" width="48" height="48" alt="vvv-prog" align="middle"></a> &nbsp; **[@vvv-prog](https://github.com/vvv-prog)** · 维护者

感谢每一位为 TokenTray 编写代码、参与测试、完善文档或反馈问题的朋友。

[提交记录](https://github.com/vvv-prog/token-tray/commits/main/) · [GitHub 贡献者统计](https://github.com/vvv-prog/token-tray/graphs/contributors)

## 致谢与许可

供应商检测和额度查询参考了 [Codenotch](https://github.com/vinzdg/codenotch)，极简玻璃主题的布局与动效参考了 [Oil UI](https://github.com/oil-oil/oil-ui)。TokenTray 是独立项目。各产品名称归相应权利人所有，提及这些名称不代表获得官方背书。

TokenTray 采用 [MIT + NO CLAUDE License](LICENSE)（`MITNC-1.0`），以源码可用的方式发布。第 2 条将 Anthropic 及该条定义的其他主体排除在授权范围之外。独立用户仍可使用 Claude Code 额度监控功能。再分发时须保留规定的声明和排除条款。第三方依赖沿用各自的许可证，详见[依赖许可声明](THIRD-PARTY-NOTICES.txt)。两份许可文件均嵌入 EXE。升级依赖后，请使用 PowerShell 7 运行 `./.github/notices.ps1 -Write`，核对并提交更新后的声明。
