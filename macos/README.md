# TokenTray for macOS

A native Rust and AppKit menu bar utility for Apple Silicon. The 0.4.15 preview supports ten interface languages. [Download the macOS 0.4.15 preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15) · [Windows](../README.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="quotas.png">
    <img width="45%" alt="Mac quota panel with sample usage" src="quotas-light.png">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="cli.png">
    <img width="45%" alt="Mac CLI version manager" src="cli-light.png">
  </picture><br>
  <sub>Sample quotas and illustrative versions · 示例额度与版本</sub>
</p>

## Updating TokenTray

**New in 0.4.15** · Choose **••• → GitHub project** to open the repository. After 7 full days and at least 20 manual panel opens, the quota tab may show a Star invitation. Click × or the link to stop reminders permanently. If ignored, it can appear once more after 60 days. Counts stay on your Mac.

**Menu bar** · The menu bar cycles through tools with current quota percentages every five seconds. Each icon fades together with its quota. Percentages line up and show one decimal place.

**Quota readings** · Hover over the menu bar percentage to see when it was last updated. If all readings expire, the last percentage stays visible in gray. Click it to open the panel. Fresh readings restore the normal appearance.

**Using 0.4.3 through 0.4.14?** Choose **••• → Check for TokenTray Updates… → Download and Restart**. If the panel covers the update dialog or you use 0.4.2 or earlier, follow the manual ZIP installation steps below.

**Update notifications** · TokenTray checks GitHub at launch and about every 12 hours while running. A newer Mac release, including a preview, appears under **•••** with its version number. Allow macOS notifications for a one-time alert per version. Click the alert to review the update. The app downloads and restarts only after you confirm.

- Turn off **••• → Automatically check for TokenTray updates** to use manual checks only. To disable this GitHub request before first launch, run `defaults write io.github.vvv-prog.TokenTray DisableAppUpdateChecks -bool true`. This setting is independent of automatic CLI updates.
- If notifications are disabled, the version is still visible under **•••**. To allow banners, use **System Settings → Notifications → TokenTray**. A version already shown in a manual update prompt does not generate another alert. After quitting, the optional CLI helper only checks CLI tools.
- The app checks published `macos-vX.Y.Z` releases from [vvv-prog/token-tray](https://github.com/vvv-prog/token-tray/releases) automatically or on demand. It skips Windows builds and drafts. You can choose **Later** without downloading the app.
- Keep the app in a writable location such as `~/Applications`. Before replacement, TokenTray checks the release asset digests, checksum list, ZIP structure, bundle identity, version, CPU architecture and ad hoc code signature. The files and checksums share the same GitHub publisher. Only proceed if you trust that publisher. This preview is not Apple-notarized.
- TokenTray swaps the app in place, preserving settings and the path used by existing CLI links. It waits up to 30 seconds for the new app to confirm startup. If startup fails it attempts to restore the old version. After a successful swap the previous app is in a hidden `.tokentray-update-…/previous/` directory next to the app. Use Finder’s **Command-Shift-Period** to show hidden items.
- Automatic CLI updates and the background helper do not update TokenTray itself. If a check fails or the app cannot be replaced, use the manual steps below.

### Interface languages

**Interface languages** · Choose English, Simplified or Traditional Chinese, Japanese, Korean, German, French, Spanish, Brazilian Portuguese or Russian under **••• → Language / 语言**. Changes apply immediately and persist across launches. System default reads the first preferred language on selection and startup. Unsupported languages use English. [Mac language resources](i18n/README.md).

The quota panel, installed list and catalog now use distinct monochrome marks for all 15 command names. The marks follow the system appearance and load from the executable without network requests. Thirteen are based on [LobeHub Icons](https://github.com/lobehub/lobe-icons), with simplified marks for Aider and ego. See [third-party notices](THIRD-PARTY-NOTICES.txt) for attribution. Product marks belong to their owners.

### Update safeguards introduced in 0.4.1

- Standalone Codex and Gemini API installs keep a recovery journal beside the executables. An interrupted replacement is rolled back on the next TokenTray launch, CLI invocation or scheduled run. If the files changed externally, automatic recovery stops and preserves the backups. Do not delete `~/.local/bin/.tokentray-pending-v1` while recovery is pending. External package managers handle their own updates.
- A failed check sets a 30-minute retry deadline. Early wakeups wait for the remaining time without holding the update lock. A competing check rechecks the deadline under the lock. Sleep and offline periods can still delay checks.
- TokenTray verifies the intended version first. If a newer build appears during installation, the completed update and the next available version are shown separately. An unreachable feed is marked unconfirmed.

## Getting started

### Install and open on macOS

This Apple Silicon preview is ad hoc signed and has no Apple notarization. Only continue if you trust the source.

1. Download the **arm64 ZIP** and **SHA256SUMS.txt** from the same [TokenTray release](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15). In Terminal, run `shasum -a 256 -c SHA256SUMS.txt` in the folder containing both files. Check that the ZIP reports **OK**.
2. Quit any older copy. Double-click the ZIP in Finder, drag **TokenTray.app** to **Applications**, then double-click it there.
3. If macOS cannot verify the developer or check the app for malicious software, dismiss the alert without moving the app to the Trash. Go to **Apple menu  → System Settings → Privacy & Security**. Scroll to **Security**, find **TokenTray** and click **Open Anyway**. Authenticate if prompted and confirm **Open**.
4. Click the quota indicator in the **menu bar** at the top of your screen. TokenTray has no Dock icon.

**No Open Anyway button?** Try opening the app once more, then return to Settings within about an hour. On a managed Mac, contact your administrator. Do not disable Gatekeeper.

**Stop** if the checksum fails, the app is damaged, or macOS reports malware or says the app will harm your Mac. Do not override these warnings. [Apple’s guide](https://support.apple.com/en-us/102445)

Click **Remaining** for quotas or **CLI Manager** for versions. **Installed** lists installed tools and **Catalog** lists other supported commands. Use **•••** for visibility, remaining versus used, and update policy.

You can review the code and build locally below. The deployment target is macOS 13. The preview was tested on Apple Silicon with macOS 27.2.1 only.

## What runs on your Mac

- **Menu bar.** Each tool shows its lowest remaining quota across active windows. A single tool stays visible. Hover for the source, window and update time. Rotation makes no extra network requests. An exclamation mark indicates less than 10% remaining. When all readings expire, the last percentage stays gray. With no reading, only the app icon appears.
- **Quotas.** TokenTray looks for 15 command names in `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin` and `~/.cargo/bin`. The panel checks Codex over HTTPS when supported, with `codex app-server` as a fallback, on startup, manual refresh and approximately every five minutes. No chat message is sent. If the query fails, the last successful reading or a local record is shown in gray. Local records may belong to a previous account. To disable Codex before launch, run `defaults write io.github.vvv-prog.TokenTray Codex -bool false`.
- **Kimi Code.** TokenTray checks `~/.kimi-code/bin/kimi` first. When direct checks are unavailable, TokenTray starts the signed-in CLI in temporary `kimi web --json` mode on IPv4 loopback, requests quota data, then stops that process. No browser or chat prompt is needed. The five-hour, weekly and monthly limits appear when available. The menu bar rotates the lowest remaining percentage. A failed check leaves the previous reading gray. Disable Kimi Code in **••• → Visible CLIs** or run `defaults write io.github.vvv-prog.TokenTray kimi -bool false` before launch. Tested with Kimi Code CLI 2.11.1. Its standalone version is checked locally only.
- **Network access.** About every five minutes, TokenTray checks Grok via HTTPS and Antigravity via its local service when available. Fallback commands are `grok usage --json` and `agy usage --json`. Only use trusted installations. Disable individual quota sources via **••• → Visible CLIs**. To opt out before launching, run `defaults write io.github.vvv-prog.TokenTray Grok -bool false` and `defaults write io.github.vvv-prog.TokenTray Antigravity -bool false`.
- **CLI management.** Opening the CLI tab checks versions using local commands and upstream sources including npm, PyPI, GitHub and vendor services. Install and update options depend on the detected distribution channel. Review the proposed command before confirming. The app can replace supported standalone Codex and Gemini API binaries. Third-party installers manage their own changes.
- **Automatic CLI updates** are off on a fresh installation. If enabled, eligible installed tools are checked about every six hours while the app runs. A manual version check can also trigger enabled updates. Quota visibility and update policy are independent. TokenTray asks you to confirm before downloading its own update.
- Preferences use the `io.github.vvv-prog.TokenTray` defaults domain. CLI policy and version reports use `~/Library/Application Support/CLIManager/`. Existing compatible settings are shared. This ZIP does not register login items, install LaunchAgents, replace a shell command or remove another manager. Avoid running two updaters for the same tools.
- For command-line use, invoke the bundled executable with `list`, `check --json`, `config` or `help`. Review output before sharing it, as it may contain local paths and versions.

## 简体中文

**0.4.15 新功能**　点开「••• → GitHub 项目主页」即可访问仓库。首次打开面板满 7 天且累计主动打开至少 20 次后，额度页底部可能显示一条 Star 邀请。点击 × 或邀请链接后不再提示。若忽略，至少 60 天后最多再显示一次。计数仅保存在本机。

**菜单栏**　每 5 秒切换一次，自动跳过没有有效额度百分比的工具。图标和数字同步淡入淡出，百分比统一保留一位小数，小数点对齐。

**额度显示**　把鼠标悬停在菜单栏百分比上，即可查看上次更新时间。所有读数都过期时，上次的百分比会变灰，仍可点击打开面板。获取新读数后恢复正常显示。

**正在使用 0.4.3 至 0.4.14？** 点开 **••• → 检查 TokenTray 更新… → 下载并重启**。如果面板挡住更新窗口，或你使用的是 0.4.2 及更早版本，请按下方步骤手动安装 ZIP。

**更新提醒**　TokenTray 启动时检查 GitHub，运行期间约每 12 小时再检查一次。发现 Mac 新版（含预览版）后，**•••** 菜单会显示版本号。允许 macOS 通知后，每个版本只提醒一次。点击通知可以查看更新，确认后才会下载并重启。

- 在「•••」中取消勾选「自动检查 TokenTray 更新」，即可仅保留手动检查。若要在首次启动前关闭此项 GitHub 请求，可执行 `defaults write io.github.vvv-prog.TokenTray DisableAppUpdateChecks -bool true`。这项设置与 CLI 自动更新相互独立。
- 系统未允许通知时，菜单仍会显示新版提示。可前往「系统设置 → 通知 → TokenTray」允许通知。手动检查已展示的版本不会再发系统提醒。退出应用后，后台助手只检查 CLI。
- 应用自动或手动检查本仓库公开的 `macos-vX.Y.Z` 发布版本，跳过 Windows 和草稿。选择「稍后」不会下载安装包。
- 请把应用放在当前用户可写的位置，例如 `~/Applications`。下载后核对附件摘要与校验清单，检查 ZIP 结构、应用标识、版本、架构及临时签名。安装包和校验值来自同一个 GitHub 仓库，仍需信任发布者。本预览版未经 Apple 公证。
- 应用在原位置替换，保留设置和现有 CLI 链接。若 30 秒内没有收到新版启动确认，会尝试恢复旧版。成功后，旧版保存在应用旁的隐藏目录 `.tokentray-update-…/previous/` 中。可在访达按 **Command-Shift-句号** 显示隐藏项。
- CLI 定时更新不会升级 TokenTray 本身。网络检查或替换失败时，可按下方步骤手动安装。

### 在 Mac 上安装和首次打开

此预览版适用于 Apple Silicon，使用临时签名，未经 Apple 公证。请先确认下载来源可信。

1. 从[同一版 TokenTray 的发布页](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15)下载 **arm64 ZIP** 和 **SHA256SUMS.txt**。在「终端」中进入存放这两个文件的文件夹，运行 `shasum -a 256 -c SHA256SUMS.txt`，确认 ZIP 文件名后显示 **OK**。
2. 如已安装旧版，请先退出。在「访达」中双击 ZIP 解压，将 **TokenTray.app** 拖入「应用程序」，再从那里双击打开。
3. 如果系统提示无法验证开发者，或无法检查 App 是否含有恶意软件，请先关闭提示，保留应用。打开 **苹果菜单  → 系统设置 → 隐私与安全性**，向下滚动到「安全性」，找到 **TokenTray**，点按 **「仍要打开」**。按提示验证身份，再点按「打开」。
4. 打开后，点击屏幕顶部**菜单栏**中的额度图标即可使用。程序坞中不会显示图标。

**找不到「仍要打开」？** 再双击一次应用，然后在约一小时内返回上述设置。如果 Mac 由单位管理，请联系管理员。无需关闭系统安全功能。

**如果校验失败、应用已损坏，或系统提示检测到恶意软件或应用将损坏电脑，请停止安装，不要强行打开。** [查看 Apple 官方说明](https://support.apple.com/zh-cn/102445)

- **菜单栏**　每个工具显示剩余额度最低的有效周期。只有一个工具有有效读数时固定显示。悬停可查看来源、周期和更新时间。轮播不会增加联网请求。剩余额度低于 10% 时显示感叹号。全部过期时保留上次百分比并显示为灰色。没有读数时只显示应用图标。
- 面板在启动时、手动刷新时及约每 5 分钟查询 Codex 额度，优先直连，必要时回退到已登录的 CLI，无需发送对话消息。查询失败时，灰色显示上次成功读数或本地记录。本地记录可能来自此前登录的账号。启动前可执行 `defaults write io.github.vvv-prog.TokenTray Codex -bool false` 关闭 Codex 查询。Grok 优先通过 HTTPS 查询，Antigravity 优先复用本地服务，不可用时回退到各自的 CLI。请只使用可信安装来源。可从右上角「••• → 显示 CLI」关闭单项查询。
- **Kimi Code**　优先识别 `~/.kimi-code/bin/kimi`。无法直连时通过已登录的 CLI 在本机回环地址临时启动服务，读取额度后关闭，无需打开浏览器或发送消息。按实际返回显示 5 小时、每周和每月额度，以剩余百分比最低的有效周期参与轮播。查询失败时保留上次读数并显示为灰色。可在「••• → 显示 CLI」关闭，或在启动前执行 `defaults write io.github.vvv-prog.TokenTray kimi -bool false`。已验证 Kimi Code CLI 2.11.1，独立安装版仅检测本机版本。
- 「CLI 管理」首次打开会联网检查版本。可切换「已安装」和「工具库」，查看更新、安装说明和批量更新入口。
- 新安装默认关闭 CLI 自动更新。开启后，应用运行期间约每 6 小时检查一次，手动检查也可触发更新。可按工具选择自动、仅通知、手动或锁定版本。隐藏额度与更新策略互相独立。
- 安装包不会添加登录项、创建定时任务、替换终端命令或停用其他管理器。已有 CLI Manager 配置会被复用，请避免重复调度。

**十种界面语言**　从「••• → 语言 / Language」选择简体中文、繁体中文、英语、日语、韩语、德语、法语、西班牙语、巴西葡语或俄语。切换立即生效，重启保留选择。启动或重新选择「跟随系统」时读取第一首选语言，未支持的语言回退到英语。 [Mac 语言资源](i18n/README.md)。

额度页、已安装列表和工具库统一使用 15 个单色品牌标志，自动适配深浅外观。图标内嵌在应用中，无需联网加载。[图标来源与许可](THIRD-PARTY-NOTICES.txt)

**0.4.1 修复**　独立安装的 Codex 和 Gemini API CLI 更新中断后，下次启动、调用命令或运行后台检查时会尝试回退。若文件已被外部修改，将停止并保留备份。失败后按 30 分钟期限复查，提前唤醒时只等待剩余时间。升级期间上游再次发布新版本时，已达成的目标版本和下一次可更新版本分开显示。

## Optional background checks

The ZIP does not register a service on its own. To keep checking after quitting the menu bar app, move it to Applications, enable automatic CLI updates under **•••** and run the helper below. It adds one LaunchAgent for the current user, active while logged in. It checks whether work is due on load and every half hour. An early wake before a retry may wait until its deadline. Existing installations with the same job label need no second registration.

如需在退出菜单栏应用后继续检查，先将应用放到「应用程序」，开启「••• → 自动更新已安装的 CLI」。下方第一行预览配置，第二行注册当前用户的后台检查。任务在登录状态下生效。已有同名后台任务的用户无需重复注册。

```sh
sh /Applications/TokenTray.app/Contents/Resources/background.sh preview
sh /Applications/TokenTray.app/Contents/Resources/background.sh install
```

To remove it, turn off automatic updates, wait for any current job to finish and run the following command before moving the app. If installed under `~/Applications`, adjust all paths accordingly.

移除前请关闭自动更新，等待正在运行的任务结束。安装在用户应用程序目录时，将路径改为 `~/Applications` 下的实际位置。

```sh
sh /Applications/TokenTray.app/Contents/Resources/background.sh remove
```

## Direct quota checks / 额度直连查询

The menu bar app can now read quotas without starting Codex or Kimi Code on each refresh. This applies to visible tools with compatible, private file-based logins. Existing visibility controls also disable direct queries. The five-minute schedule, five-second rotation and CLI management commands are unchanged.

- Codex reads the ChatGPT access token and account ID from `auth.json` under `CODEX_HOME` (normally `~/.codex`) for `https://chatgpt.com/backend-api/wham/usage`.
- Standard Kimi Code standalone installations use the unexpired access token in `~/.kimi-code/credentials/kimi-code.json` for `https://api.kimi.com/coding/v1/usages`.
- TokenTray uses the system libcurl with TLS verification and no redirects. It does not save tokens, renew logins or log responses. For unsupported configurations, failed requests or incompatible data it delegates to the existing CLI checks. HTTP 429 skips the immediate retry and uses the existing stale-reading and backoff behavior.

已显示的 Codex 和 Kimi Code 在标准文件登录配置下可直接读取额度，减少启动 CLI 的次数。仅使用现有访问令牌和必要的账号标识访问上方对应的固定 HTTPS 地址，不跟随重定向，不保存令牌或响应日志。隐藏对应工具可停止查询。配置不兼容、查询失败或数据格式不符时交回原 CLI 处理。收到 HTTP 429 时不立即重试，沿用过期标记和退避机制。点击「•••」时面板会先收起，设置菜单单独显示。

## Build and verify

Use Xcode Command Line Tools and a recent stable Rust toolchain. Run from the repository root.

```sh
cd macos
python3 check-languages.py
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
sh build.sh
sh test-languages.sh
open dist/TokenTray.app
```

Use a fresh output directory for repeat builds, for example `sh build.sh dist-next`. The build copies the license and dependency notices into the bundle. The command `dist/TokenTray.app/Contents/MacOS/TokenTray --smoke --check-manager` opens the UI and uses real version services without installing updates.

### Grok and Antigravity / Grok 与 Antigravity（0.4.13）

- With a single compatible xAI login in a private `~/.grok/auth.json`, the menu bar checks `https://cli-chat-proxy.grok.com/v1/billing?format=credits`. Missing usage percentages are never interpreted as a full balance.
- If an installed `agy` is already listening locally, TokenTray checks its executable and loopback port against a private `~/.gemini/antigravity-cli/daemon/cli_*.json` file before requesting the quota summary over HTTP on `127.0.0.1`, without proxies or redirects. TokenTray does not start a background service.
- Unsupported setups and failed checks use the original CLI commands. Rate limiting (HTTP 429) triggers backoff instead. The `--all` command still uses the CLI for both providers.

菜单栏可使用权限受限的 Grok 登录文件中的单一 xAI 登录，直连上述固定地址。未返回明确用量时不会推算剩余额度。Antigravity 仅复用已运行的本机服务，核对程序路径和监听端口后读取额度，不另启常驻服务。配置不兼容、服务未运行或数据无效时回退到原 CLI。遇到限流时退避，避免立即重复请求。

### Optional desktop shortcut / 可选桌面快捷方式（0.4.15）

With TokenTray installed at `/Applications/TokenTray.app`, run this once to create a desktop shortcut. Existing paths are never overwritten.

将 0.4.15 预览版放在“应用程序”文件夹后，可运行一次以下命令创建桌面入口。已有同名文件时会停止安装。

```sh
/Applications/TokenTray.app/Contents/MacOS/TokenTray --install-desktop-shortcut
```

While TokenTray runs, the desktop icon follows the system appearance independently of global icon styling. Finder can take a few seconds to refresh. When TokenTray quits, the last icon stays until the next launch. The icon of the app bundle in Applications remains unchanged. TokenTray uses a short-lived process to switch icons. If the operation times out after three seconds, the previous icon may remain. No helper stays running. The two signed launchers live at `~/Desktop/TokenTray.app` and `~/Library/Application Support/TokenTray/Alternate.app`. To remove the feature, quit TokenTray and move just these two launchers to the Trash.

运行时，桌面入口随系统外观切换浅蓝毛玻璃和深黑金属图标，访达可能延迟几秒刷新。图标切换由短时进程处理，3 秒超时后可能保留原图标。退出后保留上次图标，下次启动时同步。不会更改“应用程序”中主程序的访达图标、其他应用的图标或全局设置，也没有额外常驻进程。如需移除，退出后仅将上面两个路径的启动器移到废纸篓。

## Mac release checks / Mac 发布检查

After local Apple Silicon checks pass, merge Mac changes directly into main. Ask the owner before publishing a release. Pushes, pull requests and tags do not start a hosted Mac. Only when developing the Mac version on Windows, run **macOS CI** manually against the development branch and verify that the successful run covers its final commit. The manual workflow becomes available once it is on the default branch.

Mac 开发以本机编译、测试和打包为准。本机测试通过后直接合入主线，正式发布前单独征得用户确认。仅当在 Windows 上开发 Mac 版时，开发助手需在 Actions 中手动运行 macOS CI，核对分支和提交。工作流进入默认分支后也可使用 `gh workflow run macos-ci.yml --ref <branch>`。

After approval, a matching `macos-vX.Y.Z` tag on a main-line commit creates an empty prerelease draft on Linux. From macos, run `bash draft-assets.sh DIRECTORY` to verify the ZIP, SHA256SUMS.txt, LICENSE and THIRD-PARTY-NOTICES.txt locally. Add `--upload` only to attach the verified files to the approved empty draft. Requires gh and jq for upload. Check the release notes and all four digests before separately approving publication. Keep Windows Latest.

经确认后，符合主线版本的 Mac 标签仅创建空的预发布草稿。先用 `bash draft-assets.sh 产物目录` 本地校验四个附件，获准后加 `--upload` 上传到草稿并核对摘要。发布前另行确认，保留 Windows Latest。

[Project license](LICENSE) · [Third-party notices](THIRD-PARTY-NOTICES.txt) · [Report a security issue](../SECURITY.md)

### Packaging future Mac updates

Keep the bundle ID, the launch acknowledgement protocol and the current file layout. From the clean build output directory, create the Apple Silicon archive with `COPYFILE_DISABLE=1 /usr/bin/zip -Xqr TokenTray-X.Y.Z-macos-arm64.zip TokenTray.app`, then run `shasum -a 256 TokenTray-X.Y.Z-macos-arm64.zip > SHA256SUMS.txt`. Replace X.Y.Z with the release version. Verify compatibility with the previous updater before publishing, particularly when changing signing or the bundle layout.
