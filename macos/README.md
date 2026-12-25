# TokenTray for macOS

A native Rust and AppKit menu bar utility for Apple Silicon. The interface is in Simplified Chinese. [Download the macOS 0.4.0 preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.0) · [Windows](../README.md)

## Getting started

1. Download the arm64 ZIP and SHA256SUMS.txt into the same directory. Run `shasum -a 256 -c SHA256SUMS.txt` there.
2. Extract the ZIP, move TokenTray.app to Applications and open it. Look for the quota indicator in the menu bar. The app has no Dock window.
3. Click **剩余额度** for quotas or **CLI 管理** for versions. **已安装** lists installed tools and **工具库** lists other supported commands. Use **•••** for visibility, remaining versus used, and update policy.

This preview uses an ad hoc signature and has no Apple notarization. macOS may block the downloaded app. You can review the code and build locally below. The deployment target is macOS 13. The preview was tested on Apple Silicon with macOS 27.2.1 only.

## What runs on your Mac

- **Quotas.** TokenTray looks for 15 command names in `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin` and `~/.cargo/bin`. It reads recent local Codex session records for limits, resets and credits. Data can be stale, missing or from the last account used. It does not send those records to a server.
- **Network access.** From first launch, detected Grok and Antigravity tools run `grok usage --json` and `agy usage --json` about every five minutes using their own sign-ins. Only use trusted installations. Disable individual quota sources via **••• → 显示 CLI**. To opt out before launching, run `defaults write io.github.vvv-prog.TokenTray Grok -bool false` and `defaults write io.github.vvv-prog.TokenTray Antigravity -bool false`.
- **CLI management.** Opening the CLI tab checks versions using local commands and upstream sources including npm, PyPI, GitHub and vendor services. Install and update options depend on the detected distribution channel. Review the proposed command before confirming. The app can replace supported standalone Codex and Gemini API binaries. Third-party installers manage their own changes.
- **Automatic CLI updates** are off on a fresh installation. If enabled, eligible installed tools are checked about every six hours while the app runs. A manual version check can also trigger enabled updates. Quota visibility and update policy are independent. TokenTray itself does not self-update.
- Preferences use the `io.github.vvv-prog.TokenTray` defaults domain. CLI policy and version reports use `~/Library/Application Support/CLIManager/`. Existing compatible settings are shared. This ZIP does not register login items, install LaunchAgents, replace a shell command or remove another manager. Avoid running two updaters for the same tools.
- For command-line use, invoke the bundled executable with `list`, `check --json`, `config` or `help`. Review output before sharing it, as it may contain local paths and versions.

## 简体中文

[下载 Apple Silicon 预览版](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.0)。解压后将 TokenTray.app 移到「应用程序」并打开，点击菜单栏图标查看额度或管理 CLI。应用使用临时签名，未经 Apple 公证，系统可能阻止直接打开。也可按下方步骤从源码构建。

- 默认读取本机 Codex 近期记录。检测到 Grok 或 Antigravity 后，会调用已登录的 CLI 联网读取额度。请只使用可信安装来源。可从右上角「••• → 显示 CLI」关闭单项查询。
- 「CLI 管理」首次打开会联网检查版本。可切换「已安装」和「工具库」，查看更新、安装说明和批量更新入口。15 个命令中只有 Codex、Grok 和 Antigravity 提供额度数据。
- 新安装默认关闭自动更新。开启后，应用运行期间约每 6 小时检查一次，手动检查也可触发更新。可按工具选择自动、仅通知、手动或锁定版本。隐藏额度与更新策略互相独立。
- 安装包不会添加登录项、创建定时任务、替换终端命令或停用其他管理器。已有 CLI Manager 配置会被复用，请避免重复调度。

## Build and verify

Use Xcode Command Line Tools and a recent stable Rust toolchain. Run from the repository root.

```sh
cd macos
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
sh build.sh
open dist/TokenTray.app
```

Use a fresh output directory for repeat builds, for example `sh build.sh dist-next`. The build copies the license and dependency notices into the bundle. The command `dist/TokenTray.app/Contents/MacOS/TokenTray --smoke --check-manager` opens the UI and uses real version services without installing updates.

[Project license](LICENSE) · [Third-party notices](THIRD-PARTY-NOTICES.txt) · [Report a security issue](../SECURITY.md)
