<h1 align="center">TokenTray</h1>

<p align="center">
  <strong>A lightweight Windows tray app for tracking AI coding quotas and reset times.</strong><br>
  8 providers · One portable EXE · ~660 KiB in v0.1.3
</p>

<p align="center">
  <a href="https://github.com/vvv-prog/token-tray/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/vvv-prog/token-tray?style=flat-square&amp;color=2463b4&amp;cacheSeconds=300"></a>
  <a href="https://github.com/vvv-prog/token-tray/releases"><img alt="Total downloads" src="https://img.shields.io/github/downloads/vvv-prog/token-tray/total?label=downloads&amp;style=flat-square&amp;color=2da44e"></a>
  <img alt="Windows x64" src="https://img.shields.io/badge/Windows-x64-0078D4?style=flat-square">
  <a href="LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/license-MITNC--1.0-805AD5?style=flat-square"></a>
</p>

<p align="center">
  <strong><a href="https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe">↓ Download token-tray.exe for Windows x64</a></strong><br>
  <a href="https://github.com/vvv-prog/token-tray/releases/latest/download/SHA256SUMS.txt">SHA-256</a> ·
  <a href="https://github.com/vvv-prog/token-tray/releases">All releases</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <img width="47%" alt="Glass highlights low quotas in apricot" src="docs/screenshots/glass-en.png">
  <img width="47%" alt="Phantom Comic shows 90.2% used" src="docs/screenshots/used-phantom-comic-en.png"><br>
  <sub>Same sample data at 150% scaling · Glass shows 9.8% remaining, Phantom Comic shows 90.2% used</sub>
</p>

Already using TokenTray? Right-click the tray icon, choose **Check for updates** and confirm the upgrade to [v0.1.3](https://github.com/vvv-prog/token-tray/releases/tag/v0.1.3).

## Why TokenTray?

Switching between Claude Code, Codex and Cursor? Click the tray icon to see which tool still has quota and when it resets, without opening each usage page.

- **One view for multiple tools.** Compare five-hour and weekly limits, check remaining Codex credits and see reset times where available.
- **Small and portable.** A native Rust and Win32 interface keeps TokenTray in a single executable. No installer, WebView2 or Electron required.
- **Use your existing sign-ins.** TokenTray detects supported CLI and IDE credentials and refreshes usage automatically. Right-click to turn off providers you don’t use.

## First run

1. Save [token-tray.exe](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe) in a writable folder such as `%LOCALAPPDATA%\Programs\TokenTray`. No setup or extraction is needed.
2. Double-click the file. Look for TokenTray in the system tray, including the hidden icons menu.
3. Click the icon for details. Right-click and choose `Providers` to select which tools to monitor.

**All providers are enabled by default.** TokenTray checks for local tools and credentials on startup and polls detected providers in parallel. It waits five minutes after each round. Sign in through the relevant CLI or IDE if needed. To disable providers before the first query, see [Privacy and settings](#privacy-and-settings).

<details>
<summary>Tray controls, themes and language</summary>

- Hover over the icon for a short summary. Windows limits its length, so some providers may be omitted.
- Left-click to toggle the details panel. Click outside it or press `Esc` to dismiss it.
- Right-click for `Refresh`, `Check for updates`, `Providers`, `Remaining`, `Used`, `Theme: Glass`, `Theme: Phantom Comic`, `中文`, `English`, `Launch at startup` and `Quit`. A grayed-out provider means TokenTray could not detect it.

Glass uses a translucent dark panel. Phantom Comic uses slanted red, black and white shapes drawn in Rust with subpixel antialiasing. The layout switches between Normal, Compact and Dense based on both provider and row counts. The initial language is Chinese for a Chinese Windows display language and English otherwise. Transparency depends on Windows desktop settings.

</details>

## Switch between remaining and used quota

Right-click the tray icon and select **Remaining** (default) or **Used**. The panel, progress bars, tray ring, tooltip and notifications follow your choice. TokenTray remembers it across restarts.

For example, 9.8% remaining becomes 90.2% used. Colors and alerts still reflect the actual quota left. Codex credits always show the balance, and unlimited plans keep their original label.

<details>
<summary>See Glass in Used mode and Phantom Comic in Remaining mode</summary>

<p align="center">
  <img width="47%" alt="Glass showing quota used" src="docs/screenshots/used-glass-en.png">
  <img width="47%" alt="Phantom Comic showing quota remaining" src="docs/screenshots/phantom-comic-en.png">
</p>

</details>

The panel scales for the display where you open it. The tray icon also adapts to Windows display scaling.

## Low quota alerts

When a current reading drops **below 10%**, a small amber dot appears on the tray ring. Hover to see the lowest reading for each affected provider. Glass highlights a low primary reading in apricot. Phantom Comic uses a slanted badge. When a weekly limit shares a row with the primary limit, an underline marks a low weekly reading. Five-hour and weekly limits are checked separately. Credit balances, unlimited plans and stale data do not trigger alerts.

TokenTray groups new alerts from each refresh into one silent Windows notification. Click it to open the details panel. During a session, a provider triggers another notification only after its readings recover to at least 10% and drop again. The tray and panel warnings remain visible even if Windows suppresses notifications.

## Providers

Available counters depend on your plan and the response. Cached or local data may be out of date.

| Provider | What you can see |
| --- | --- |
| **Antigravity** | Built-in and third-party models, each with 5-hour and weekly limits |
| **Claude Code** | 5-hour and weekly limits |
| **Codex (OpenAI)** | 5-hour and weekly limits, plus credits from the online response |
| **Cursor** | Plan and API quotas |
| **GitHub Copilot** | Premium requests, chat and completions (limited counters only) |
| **GLM (Z.ai)** | 5-hour and weekly limits, or current quota |
| **Grok (xAI)** | Current billing period |
| **WorkBuddy** | Context space left in the latest local session |

<details>
<summary>Local files, environment variables and GLM setup</summary>

`~` denotes `%USERPROFILE%`.

| Provider | Local sources |
| --- | --- |
| **Antigravity** | `~\.gemini\antigravity*\daemon\hub_*.json`<br>`agy.exe` |
| **Claude Code** | `~\.claude\.credentials.json`<br>`~\.claude\credentials.json` |
| **Codex (OpenAI)** | `~\.codex\auth.json`<br>`~\.codex\state_5.sqlite` |
| **Cursor** | `%APPDATA%\Cursor\User\globalStorage\state.vscdb`<br>`%APPDATA%\Cursor\Local State` |
| **GitHub Copilot** | `GH_TOKEN`<br>`GITHUB_TOKEN`<br>`%APPDATA%\GitHub CLI\hosts.yml`<br>`~\.config\gh\hosts.yml`<br>`github-copilot` |
| **GLM (Z.ai)** | `GLM_API_KEY`<br>`%APPDATA%\token-tray\glm.json`<br>`%APPDATA%\codenotch\glm.json`<br>`~\.claude\settings.json` |
| **Grok (xAI)** | `~\.grok\auth.json` |
| **WorkBuddy** | `~\.workbuddy\workbuddy.db` |

- **Antigravity** first contacts the language server on `127.0.0.1` with a local CSRF token. Only this loopback request bypasses proxy and certificate checks. If needed, it runs `agy.exe --sandbox --print-timeout 30s --print /usage`, searching `%LOCALAPPDATA%\agy\bin`, `~\.gemini\bin`, then absolute directories on `PATH`. Use a trusted CLI.
- **Codex** can use the database to locate up to eight recent unarchived session logs and read the last 256 KiB of each until it finds quota data.
- **Copilot** also checks `hosts.json` and `apps.json` under `%LOCALAPPDATA%\github-copilot` and `~\.config\github-copilot`. It reads files directly and does not invoke `gh`.
- **GLM** uses the sources above in order. `GLM_API_KEY` selects Z.ai. In `glm.json`, set `api_key` and optionally `base_url` (default `https://api.z.ai`, use `https://open.bigmodel.cn` for BigModel). Only HTTPS URLs under `z.ai` or `bigmodel.cn` select a fixed endpoint. Claude settings require a matching `env.ANTHROPIC_BASE_URL` and either `ANTHROPIC_AUTH_TOKEN` or `ANTHROPIC_API_KEY` in `env`.

</details>

## Privacy and settings

TokenTray reads credentials without editing them. Online checks send authentication data, including account identifiers where required, to provider services via WinHTTP. Quota requests never follow redirects. WorkBuddy is local only. Some interfaces are internal and may change. The external Antigravity CLI manages its own network and file access.

Theme, language, quota display mode and disabled providers are saved in `%APPDATA%\token-tray\config.json`. Startup is controlled separately by `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. To opt out before first launch, create the settings file with e.g. `{"disabled_providers":["copilot","glm"]}`. Disabling a provider stops future polls but does not cancel requests already in progress. Keep credential files and session logs out of issues and commits.

Please follow the [security policy](SECURITY.md#reporting-a-vulnerability) to report vulnerabilities privately.

## Updates and rollback

Right-click **Check for updates**. If a newer stable release is available, confirm once to download, verify, replace the executable in place and restart. There are no scheduled checks.

<details>
<summary>Verification, automatic rollback and backups</summary>

- TokenTray checks the asset size, GitHub’s SHA-256 digest and `SHA256SUMS.txt`, then verifies the file on disk before launch. Missing or mismatched checksums stop installation.
- The old process waits for the new tray icon and popup to initialize. It attempts rollback if launch fails, readiness takes longer than 12 seconds or the new process exits within 600 ms of signaling readiness. Follow the backup prompt if restoration is blocked. Later failures require manual rollback.
- Each successful update keeps a separate backup beside the executable, for example `token-tray.previous-0.1.0-1234abcd.exe`. Remove unwanted backups after confirming the new version works.

**Update source** is set at build time. The release workflow embeds the publishing GitHub repository’s public HTTPS URL. For local builds, optionally set `repository` under `[package]` in `Cargo.toml` to `https://github.com/OWNER/REPO`. Without a configured repository, local builds display a message and make no update request.

</details>

<details>
<summary>Manual update</summary>

1. Download the new `token-tray.exe` and `SHA256SUMS.txt` from this repository’s **Releases** into a temporary folder. Run `Get-FileHash .\token-tray.exe -Algorithm SHA256` there and compare the hash with the checksum. Stop if they differ.
2. Select `Quit` and wait for TokenTray to exit. Rename the installed file to `token-tray.previous.exe` and put the new `token-tray.exe` in its original location.
3. Start the new version and check the menu version and your settings. Keeping the same path preserves startup behavior. If you moved the executable and previously enabled `Launch at startup`, toggle it off and back on in the new location.

Settings live outside the program folder. No credentials need to be copied. To roll back, quit the new version and restore the backup under the original filename. If the release notes mention a settings migration, back up `%APPDATA%\token-tray\config.json` before upgrading if it exists.

</details>

## Build

TokenTray uses Rust and native Win32, GDI and DWM. The v0.1.3 x64 executable is about 660 KiB.

Use stable Rust on Windows x64 (tested with `x86_64-pc-windows-gnu`). Exit an existing copy before rebuilding to the same path.

```powershell
cargo fetch --locked --target x86_64-pc-windows-gnu
$env:RUSTFLAGS = "-D warnings"
cargo check --offline --locked
cargo test --offline --locked
cargo build --release --offline --locked
```

Local builds can contain user paths. Use the release workflow for distribution. The executable is written to `target\release\token-tray.exe`. Pushing a tag matching the package version (e.g. `v0.1.3`) builds a draft GitHub Release with the executable, SHA-256 checksum, license and dependency notices. The workflow checks the uploaded SHA-256 digests of all four assets. Review the draft and publish it manually only after the workflow succeeds.

## Contributors

<a href="https://github.com/vvv-prog"><img src="https://avatars.githubusercontent.com/u/256026992?v=4&amp;s=96" width="48" height="48" alt="vvv-prog" align="middle"></a> &nbsp; **[@vvv-prog](https://github.com/vvv-prog)** · Maintainer

Thanks to everyone who helps improve TokenTray through code, testing, documentation or bug reports.

[Commit history](https://github.com/vvv-prog/token-tray/commits/main/) · [Contributors on GitHub](https://github.com/vvv-prog/token-tray/graphs/contributors)

## Credits and license

Provider discovery and quota queries draw on [Codenotch](https://github.com/vinzdg/codenotch). The Glass layout and animation were inspired by [Oil UI](https://github.com/oil-oil/oil-ui). TokenTray is an independent project. Product names belong to their respective owners and do not imply endorsement.

TokenTray is source-available under the [MIT + NO CLAUDE License](LICENSE) (`MITNC-1.0`). Section 2 excludes Anthropic and the other parties defined there. Independent users can still monitor Claude Code quotas. Redistributors must preserve the required notices and exclusions. Third-party dependencies retain their [original licenses](THIRD-PARTY-NOTICES.txt). The executable embeds both license files. After changing dependencies, run `./.github/notices.ps1 -Write` in PowerShell 7, review the notices and commit them.
