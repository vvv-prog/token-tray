<h1 align="center">TokenTray</h1>

<p align="center">
  <strong>Track AI coding quotas, reset times and CLI updates in the Windows system tray or Mac menu bar.</strong><br>
  <a href="https://github.com/vvv-prog/token-tray/releases/tag/v0.2.10"><img alt="Windows v0.2.10" src="https://img.shields.io/badge/Windows-v0.2.10-2563a0?style=flat-square"></a>
  <a href="https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15"><img alt="macOS v0.4.15 Preview" src="docs/badges/macos-v0.4.15.svg"></a>
  <a href="https://github.com/vvv-prog/token-tray/releases"><img alt="Total downloads" src="docs/badges/downloads.svg"></a>
  <a href="LICENSE"><img alt="MITNC-1.0" src="https://img.shields.io/badge/license-MITNC--1.0-805AD5?style=flat-square"></a>
</p>

[简体中文](README.zh-CN.md) · [**Download**](#downloads) · [Compare platforms](#platform-comparison) · [Windows guide](#windows-system-tray) · [Mac guide](#macos-menu-bar) · [All releases](https://github.com/vvv-prog/token-tray/releases)

<p align="center">
  <a href="docs/demo/tokentray-windows-en.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/tokentray-windows-en.png">
      <source type="image/webp" srcset="docs/demo/tokentray-windows-en.webp">
      <img src="docs/demo/tokentray-windows-en.png" width="49%" alt="TokenTray on Windows with sample data. Compare quotas, switch to used percentages and follow a CLI update.">
    </picture>
  </a>
  <a href="docs/demo/tokentray-mac-en.webp">
    <picture>
      <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/tokentray-mac-en.png">
      <source type="image/webp" srcset="docs/demo/tokentray-mac-en.webp">
      <img src="docs/demo/tokentray-mac-en.png" width="49%" alt="TokenTray for macOS with sample data. The menu bar cycles between tools, the panel compares remaining quotas, and CLI Manager shows available updates.">
    </picture>
  </a>
</p>

## Why TokenTray?

- **Compare quotas in one place.** See which coding tools have capacity left and when their limits reset. TokenTray uses your existing sign-ins.
- **Spot low quotas.** Glass panels flag readings below 10% in orange and below 5% in red. Five-hour and weekly limits are tracked separately where available.
- **Manage command-line tools (CLIs).** Check installed versions and update supported tools individually or in batches. Automatic CLI updates are opt-in and depend on the installation channel.

## Downloads

| Edition | Version | Download |
|---|---|---|
| Windows x64 · Installer (recommended for most users) | [v0.2.10 stable](https://github.com/vvv-prog/token-tray/releases/tag/v0.2.10) | [Download installer](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray-setup-x64.exe) · [SHA-256](https://github.com/vvv-prog/token-tray/releases/latest/download/SHA256SUMS-setup.txt) |
| Windows x64 · Portable | [v0.2.10 stable](https://github.com/vvv-prog/token-tray/releases/tag/v0.2.10) | [Portable EXE](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe) · [SHA-256](https://github.com/vvv-prog/token-tray/releases/latest/download/SHA256SUMS.txt) |
| macOS · Apple Silicon | [v0.4.15 preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15) | [Download ZIP](https://github.com/vvv-prog/token-tray/releases/download/macos-v0.4.15/TokenTray-0.4.15-macos-arm64.zip) · [SHA-256](https://github.com/vvv-prog/token-tray/releases/download/macos-v0.4.15/SHA256SUMS.txt) |

**Windows** · Choose the installer for a Start menu shortcut or the portable EXE to run without setup. **Mac** · Download the Apple Silicon ZIP and follow the [first-launch instructions](#install-and-open-on-macos). GitHub’s **Latest** points to the Windows stable release.

## Platform comparison

| Feature | Windows x64 | macOS 13+ · Apple Silicon |
|---|---|---|
| Quick view | Hover over the tray ring for a quota summary | The menu bar cycles through tools and percentages every 5 seconds |
| Quota sources | [10 providers](#providers), including Claude Code, Codex and Cursor | 4 sources — Codex, Kimi Code, Grok and Antigravity |
| CLI detection | 18 built-in tools | 15 command names. Multiple commands can point to one tool. |
| Appearance | Glass, Light Glass or Phantom Comic | Follows the system’s light or dark appearance |
| Interface languages | 10 | 10 |

**Before first launch** · TokenTray can query providers using your existing credentials. To limit these checks, see [Windows settings](#privacy-and-settings) or [Mac settings](macos/README.md#what-runs-on-your-mac).

## macOS menu bar

**Menu bar** · The menu bar cycles through tools with current quota percentages every five seconds. Each icon fades together with its quota. Percentages line up and show one decimal place.

**Quota readings** · Hover over the menu bar percentage to see when it was last updated. If all readings expire, the last percentage stays visible in gray. Click it to open the panel. Fresh readings restore the normal appearance.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="macos/quotas.png">
    <img width="45%" alt="Sample quota windows and reset times in the Mac menu bar" src="macos/quotas-light.png">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="macos/cli.png">
    <img width="45%" alt="Installed tools and the CLI catalog on macOS" src="macos/cli-light.png">
  </picture><br>
  <sub>Native Mac views · Sample quotas and illustrative version status</sub>
</p>

- **Quotas** · From first launch, TokenTray uses existing sign-ins for online quota checks. Codex, Kimi Code and Grok support direct HTTPS queries. Antigravity can reuse a running local service. All four support CLI fallback. [Disable queries before opening](macos/README.md#what-runs-on-your-mac) or use **••• → Visible CLIs**.
- **CLI Manager** checks versions on first visit. Browse installed tools and the catalog, then choose automatic updates, notifications, manual updates or a version hold. Multiple command names may share one program.
- **App update preferences** are separate from CLI updates. Turn off **••• → Automatically check for TokenTray updates** for manual checks only. [Details and first-launch opt-out](macos/README.md#updating-tokentray) · [Optional background CLI checks](macos/README.md#optional-background-checks)

### Install and open on macOS

This Apple Silicon preview is ad hoc signed and has no Apple notarization. Only continue if you trust the source.

1. Download the **arm64 ZIP** and **SHA256SUMS.txt** from the same [TokenTray release](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15). In Terminal, run `shasum -a 256 -c SHA256SUMS.txt` in the folder containing both files. Check that the ZIP reports **OK**.
2. Quit any older copy. Double-click the ZIP in Finder, drag **TokenTray.app** to **Applications**, then double-click it there.
3. If macOS cannot verify the developer or check the app for malicious software, dismiss the alert without moving the app to the Trash. Go to **Apple menu  → System Settings → Privacy & Security**. Scroll to **Security**, find **TokenTray** and click **Open Anyway**. Authenticate if prompted and confirm **Open**.
4. Click the quota indicator in the **menu bar** at the top of your screen. TokenTray has no Dock icon.

**No Open Anyway button?** Try opening the app once more, then return to Settings within about an hour. On a managed Mac, contact your administrator. Do not disable Gatekeeper.

**Stop** if the checksum fails, the app is damaged, or macOS reports malware or says the app will harm your Mac. Do not override these warnings. [Apple’s guide](https://support.apple.com/en-us/102445)

The app follows your first preferred language by default. The deployment target is macOS 13. You can also [build from source](macos/README.md#build-and-verify).

[Full Mac setup and build guide](macos/README.md)

<details>
<summary>Mac updates and migration from older previews</summary>

**Using 0.4.3 through 0.4.14?** Choose **••• → Check for TokenTray Updates… → Download and Restart**. If the panel covers the update dialog or you use 0.4.2 or earlier, follow the manual ZIP installation steps above.

**Update notifications** · TokenTray checks GitHub at launch and about every 12 hours while running. A newer Mac release, including a preview, appears under **•••** with its version number. Allow macOS notifications for a one-time alert per version. Click the alert to review the update. The app downloads and restarts only after you confirm.

</details>

<details>
<summary>Mac appearance and language settings</summary>

**New in 0.4.15** · Choose **••• → GitHub project** to open the repository. After 7 full days and at least 20 manual panel opens, the quota tab may show a Star invitation. Click × or the link to stop reminders permanently. If ignored, it can appear once more after 60 days. Counts stay on your Mac.

**Interface languages** · Choose English, Simplified or Traditional Chinese, Japanese, Korean, German, French, Spanish, Brazilian Portuguese or Russian under **••• → Language / 语言**. Changes apply immediately and persist across launches. System default reads the first preferred language on selection and startup. Unsupported languages use English.

</details>

## Windows system tray

The native Rust and Win32 app runs without WebView2 or Electron. Choose the installer or run the portable EXE directly.

<p align="center">
  <img width="47%" alt="Remaining quotas and low quota alerts in Glass" src="docs/screenshots/glass-en.png">
  <img width="47%" alt="Installed tools and available updates in Light Glass" src="docs/screenshots/cli-light-en.png"><br>
  <sub>Two tabs in one tray app · Sample data at 150% scaling</sub>
</p>

**New in v0.2.10** · Right-click **Quota accounts** to configure MiniMax, DeepSeek and GLM, reuse an eligible MiniMax CLI login or opt into the [Harness balance plugin](plugins/dsh-balance). See [provider setup](#providers).

**New in v0.2.8** · Choose a refresh interval from the tray menu. Repeated clicks during a full refresh share the same round. Antigravity uses the dedicated [agy usage command](https://antigravity.google/docs/cli/commands/usage/) when available.

**GitHub project** · Right-click the tray icon and choose **GitHub project** to open the repository. After 7 days and 20 manual panel opens, the quota tab may show a small Star invitation. Dismiss it with × or follow the Star link to hide it permanently. If ignored, it can appear once more after 60 days. These counters stay on your PC.

### First run

**Installer** — Run `token-tray-setup-x64.exe` to install for your account in `%LOCALAPPDATA%\Programs\TokenTray-Installed` without admin rights. Setup creates a Start menu shortcut and offers a desktop shortcut and launch at sign-in. Keep portable copies outside this folder.

After setup you can delete the installer. Launch at startup is off by default. Enable it during setup or right-click the tray icon and choose **Launch at startup**.

If a shortcut name is taken, setup keeps the original and uses `TokenTray (Installed)` or a numbered name. Uninstall preserves modified shortcuts and older links whose ownership cannot be verified.

Both editions share your settings. Only one copy runs at a time. Before switching, disable startup in the original copy and quit it. Setup preserves an existing TokenTray startup command and hides the startup option if the entry is occupied.

**Keep the icon visible** · Drag TokenTray from the hidden icons menu to the area beside the clock. Starting with v0.2.5, installed copies use a stable icon ID so Windows can remember your choice across updates. You may need to move the new icon once.

**Portable**

1. Save [token-tray.exe](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray.exe) in a writable folder such as `%LOCALAPPDATA%\Programs\TokenTray`. No setup or extraction is needed.
2. Double-click the file. Look for TokenTray in the system tray, including the hidden icons menu.
3. Click the icon for details. Right-click and choose `Providers` to select which tools to monitor.

**All providers are enabled by default.** TokenTray checks for local tools and credentials on startup and polls up to three detected providers at a time. Under `Auto-refresh interval`, choose 1, 3, 5 (default), 10 or 15 minutes after each full round. With longer intervals, failed or cached readings are retried after five minutes. Cached readings do not trigger low-quota alerts. Sign in through the relevant CLI or IDE if needed. To disable providers before the first query, see [Privacy and settings](#privacy-and-settings).

<details>
<summary>Tray controls, themes and language</summary>

- Hover over the icon for a short summary. Windows limits its length, so some providers may be omitted.
- Left-click to toggle the details panel. Click outside it or press `Esc` to dismiss it.
- Right-click for `Refresh`, `Quota accounts`, `Auto-refresh interval`, `Check for updates`, `Providers`, `Remaining`, `Used`, `CLI manager`, `Theme: Glass`, `Theme: Light Glass`, `Theme: Phantom Comic`, `Language`, `Launch at startup` and `Quit`. A grayed-out provider means TokenTray could not detect it.

Glass uses deep navy surfaces and Light Glass uses cool whites. Both use mint progress bars for healthy quotas and highlight the card under the pointer. Phantom Comic uses slanted red, black and white shapes drawn in Rust with subpixel antialiasing. The layout switches between Normal, Compact and Dense based on both provider and row counts.

</details>

### Windows languages

<details>
<summary>Choose a language or follow Windows</summary>

The installer and portable app support English, Simplified and Traditional Chinese, Japanese, Korean, German, French, Spanish, Brazilian Portuguese and Russian. Right-click the tray icon and choose **Language**. Your choice applies immediately and is saved. Choose **System default** to follow the Windows display language on startup. After a system language change, restart the app or select that option again. An existing saved language takes priority.

Taiwan, Hong Kong and Macao default to Traditional Chinese. Mainland China and Singapore use Simplified Chinese. Portuguese uses Brazilian Portuguese. Unsupported languages fall back to English.

Setup and uninstall each read the current display language independently. Their language selectors affect only that operation. Silent operations skip the selector.

</details>

### CLI manager

Open **CLI** to see installed tools, with available updates first. **Catalog** lists tools you can add. Switch tabs with `Tab` and turn pages with the mouse wheel or arrow keys. Both tabs share the same window size.

<p align="center">
  <img width="47%" alt="Background update in Glass" src="docs/screenshots/cli-progress-en.png">
  <img width="47%" alt="CLI manager in Phantom Comic" src="docs/screenshots/cli-comic-en.png"><br>
  <sub>Task 1 of 2 in progress · Available updates in Phantom Comic · Illustrative versions and quotas</sub>
</p>

| Action | What happens |
|---|---|
| Check for updates | Checks tool versions on the CLI tab. The first visit also starts a scan. The command of the same name in the main tray menu updates TokenTray itself. |
| Update / Update all | Recognized built-ins with a newer version and a matching update command run in the background. The bulk button appears when at least two tools qualify. The moving bar indicates activity. TokenTray checks installed versions again afterwards. |
| Daily auto-update | Enable it under **CLI manager** in the tray menu. While running, TokenTray checks about every 24 hours and updates eligible built-ins only. It never adds new tools on a schedule. |
| Install / Run updater | New installs, custom commands and self-updates without a confirmed newer version require confirmation. For unsupported installations, see the original distribution channel. |

<details>
<summary>All 18 tools, installation channels and privacy</summary>

- **npm** covers Gemini CLI, OpenAI Codex CLI, Claude Code, OpenCode, Qwen Code, GitHub Copilot CLI and Cline. TokenTray checks the global prefix, package name and launcher. It skips the Codex desktop app’s bundled executable and keeps OpenCode 1.x and 2.x on their respective packages.
- [MiniMax CLI](https://github.com/MiniMax-AI/cli) (`mmx` / `mmx-cli`), [MiniMax Code](https://github.com/MiniMax-AI/minimax-code/blob/main/docs/installation.md) (`mcode` / `@minimax-ai/code`) and [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/apps/cli/README.md) use the public npm `latest` tag, which can include release candidates. TokenTray checks the Windows `.cmd` launcher, package identity and entry point before reading the local package version. Manual and opt-in daily updates require a matching global npm prefix and inventory, and the public registry. Updates pin the checked version and verify the result. Private prefixes support checks only. Temporary npx runs, unrelated namesakes and desktop apps do not establish an npm installation.
- [ZCode](https://github.com/zai-org/ZCode/blob/main/apps/zcode-cli/docs/usage/01-quickstart.md) supports local checks only. TokenTray looks on PATH for `zcode`, `zcode-windows-x64` or `zcode-windows-arm64` executables or CMD/BAT launchers referencing the CLI entry point and checks `--version` and `--help`. Desktop releases do not establish the CLI version, so upstream comparison and upgrades are disabled. Z.ai’s `coding-helper` is a separate configuration utility.
- Existing custom entries matching these commands, packages or IDs retain manual control. Back up and remove the matching custom definition to use built-in management. CLI management is independent of usage checks and model choices in other coding tools.
- **Python** tools Aider and Kimi CLI require a matching pip, pipx or uv environment.
- **Native installations** include Antigravity CLI, Cursor Agent, Goose and Grok Build. Some Claude Code, OpenCode and Copilot installations also support self-updates. Support depends on the local version and installation channel. Gemini API CLI supports version checks and requires manual upgrades.
- Version checks run local commands and contact npm, PyPI, GitHub or vendor services as needed. TokenTray reads the Cursor Agent version from the Windows installer script without executing it. Use trusted PATH entries, tool settings and package sources. TokenTray’s rollback mechanism does not cover third-party tools.
- Daily settings live in `%APPDATA%\token-tray\cli.json`. Manual scans read disabled IDs and compatible custom tools from `%USERPROFILE%\.aicli-manager\config.json` without modifying it. Daily updates pause while standalone AI CLI Manager is running. Quit it and disable its startup entry if switching to TokenTray.

</details>

### Switch between remaining and used quota

Right-click the tray icon and select **Remaining** (default) or **Used**. The panel, progress bars, tray ring, tooltip and notifications follow your choice. TokenTray remembers it across restarts.

For example, 9.8% remaining becomes 90.2% used. Colors and alerts still reflect the actual quota left. Codex credits always show the balance, and unlimited plans keep their original label.

<details>
<summary>See Glass in Used mode and Phantom Comic in Remaining mode</summary>

<p align="center">
  <img width="47%" alt="Glass showing quota used" src="docs/screenshots/used-glass-en.png">
  <img width="47%" alt="Phantom Comic showing quota remaining" src="docs/screenshots/phantom-comic-en.png">
</p>

<p align="center">
  <img width="47%" alt="Remaining in Light Glass" src="docs/screenshots/light-glass-en.png">
  <img width="47%" alt="Used in Phantom Comic" src="docs/screenshots/used-phantom-comic-en.png"><br>
  <sub>Same sample data · 9.8% remaining equals 90.2% used</sub>
</p>

</details>

The panel scales for the display where you open it. The tray icon also adapts to Windows display scaling.

### Low quota alerts

When any current reading falls **below 10%**, a dot appears at the lower right of the tray ring. Hover to see affected providers. Both Glass themes use orange for 5% to under 10% remaining and red for **under 5%**. A low weekly reading gets its own underline, independent of the primary limit. Phantom Comic uses a slanted badge. Codex credits, unlimited plans and stale data do not trigger alerts.

TokenTray groups new alerts from each refresh into one silent Windows notification. Click it to open the details panel. During a session, a percentage-based provider triggers another notification only after its readings recover to at least 10% and drop again. The tray and panel warnings remain visible even if Windows suppresses notifications.

DeepSeek alerts separately below **CNY 10** or **USD 1**, or when the API reports insufficient balance. If an unavailable account returns no wallets, the panel shows Unavailable and clears the previous balance. Each currency rearms after recovery. Cash stays in its original currency in both views and is excluded from the tray percentage.

### Providers

**Quota accounts** stays available even without a key or installed CLI. Select a source and, where applicable, the site matching your login. Save each row separately. Saving requests a refresh of enabled providers. Refresh alone uses saved settings. Check **Providers** if a row is disabled.

- **API key** replaces the selected row with a new key encrypted for the current Windows user by DPAPI in `%LOCALAPPDATA%\token-tray\<provider>.dpapi`. The key is never prefilled. Saving another source replaces that record. **Clear** deletes it and restores Automatic. Existing environment settings and plaintext files remain active. Clear before uninstalling if you want the protected records removed.
- **Automatic** uses the environment and legacy files listed below first. An invalid explicit MiniMax key or file blocks CLI fallback. **Env / file** excludes CLI fallback. With no plan key or file, Automatic can use `MINIMAX_REGION=cn|global` or the matching official `MINIMAX_BASE_URL`. For an absent or conflicting region, select **mmx** and the correct site explicitly. The CLI uses its own account, including an absolute local `MMX_CONFIG_DIR` if supplied.
- TokenTray checks the npm entry digest of [mmx-cli 1.0.31](https://github.com/MiniMax-AI/cli/blob/main/src/commands/quota/show.ts) under `%APPDATA%\npm` or the standard Node directory. Use a trusted Node.js installation under Program Files or LocalAppData Programs and trusted package dependencies. Automatic discovery skips unsupported versions. Daily updates skip mmx-cli 1.0.31. Manual and bulk upgrades warn before replacing it. After upgrading or with a custom prefix, select **API key**, the matching site and a plan key. Each poll runs `mmx quota show --output json` once, non-interactively, with fixed region and origin, a 12-second timeout and 256 KiB per output stream. The CLI owns login and token refresh. Run `mmx auth login` separately if signed out. Explicit remaining percentages take priority over legacy counts. Unlimited windows show ∞. Missing windows are omitted. Pay-as-you-go CLI balances use the account alert switch and threshold, without guessing a currency.
- **DSH** requires a running, compatible Harness Host and the separately enabled [optional bundle](plugins/dsh-balance). Its recharge wallets use the balance thresholds above. Bonus wallets are shown separately. Neither DSH nor mmx reuses a stale balance. For DeepSeek API access, choose **API key**. No supported standalone quota export was confirmed for mcode, dsh or ZCode. For GLM, choose **API key** and `open.bigmodel.cn` or `api.z.ai`, or use the existing sources below. TokenTray does not read ZCode login storage.

Available counters depend on your plan and the response. Cached or local data may be out of date.

| Provider | What you can see |
| --- | --- |
| **Antigravity** | Built-in and third-party models, each with 5-hour and weekly limits |
| **Claude Code** | 5-hour and weekly limits |
| **Codex (OpenAI)** | 5-hour and weekly limits, plus credits from the online response |
| **Cursor** | Plan and API quotas |
| **GitHub Copilot** | Premium requests, chat and completions (limited counters only) |
| **DeepSeek API** | API account balance in CNY and/or USD, separate from periodic plan limits |
| **MiniMax M Plan / Token Plan** | 5-hour and weekly remaining percentages for the shared general pool |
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
| **DeepSeek API** | `DEEPSEEK_API_KEY`<br>`%APPDATA%\token-tray\deepseek.json` |
| **MiniMax M Plan / Token Plan** | `MINIMAX_PLAN_KEY` + `MINIMAX_BASE_URL`<br>`%APPDATA%\token-tray\minimax.json` |
| **GLM (Z.ai)** | `GLM_API_KEY`<br>`ZHIPUAI_API_KEY`<br>`ZAI_API_KEY`<br>`%APPDATA%\token-tray\glm.json`<br>`%APPDATA%\codenotch\glm.json`<br>`~\.claude\settings.json` |
| **Grok (xAI)** | `~\.grok\auth.json` |
| **WorkBuddy** | `~\.workbuddy\workbuddy.db` |

- **Antigravity** first contacts the language server on `127.0.0.1` with a local CSRF token. Only this loopback request bypasses proxy and certificate checks. If the bridge is unavailable, TokenTray checks `agy --help` once per detected binary revision per session. It runs `agy usage` when advertised, falling back to `agy.exe --sandbox --print-timeout 30s --print /usage` for older versions or incompatible output. The CLI handles authentication. TokenTray looks for it in `%LOCALAPPDATA%\agy\bin`, `~\.gemini\bin`, then absolute directories on `PATH`. Use a trusted CLI.
- **Codex** can use the database to locate up to eight recent unarchived session logs and read the last 256 KiB of each until it finds quota data.
- **Copilot** also checks `hosts.json` and `apps.json` under `%LOCALAPPDATA%\github-copilot` and `~\.config\github-copilot`. It reads files directly and does not invoke `gh`.
- **DeepSeek** reads `total_balance`, including granted and topped-up funds, from the [official balance endpoint](https://api-docs.deepseek.com/api/get-user-balance/). Use the environment key first or put `{"api_key":"YOUR_KEY"}` in the file above. If set, `DEEPSEEK_BASE_URL` or the file’s `base_url` must select `https://api.deepseek.com`.
- **MiniMax** uses the [published plan endpoint](https://platform.minimax.io/docs/m-plan/usage-rules) `/backend/account/token_plan/remains_percent`. Supply a plan key and explicitly select `https://api.minimax.cn` (China) or `https://api.minimax.io` (global). Environment settings take priority. Alternatively use `{"api_key":"YOUR_PLAN_KEY","base_url":"https://api.minimax.io"}` in the file above. This direct plan route excludes OAuth and pay-as-you-go `sk-api-` keys. TokenTray converts the general pool’s used percentages to remaining percentages.
- Choose the site matching your account. TokenTray never retries a key on another site. Restrict access to plaintext JSON files and keep credentials out of repositories and screenshots.
- **GLM** uses the sources above in order. `GLM_API_KEY` defaults to Z.ai. Set `GLM_BASE_URL=https://open.bigmodel.cn` for China. The site-specific alternatives are `ZHIPUAI_API_KEY` (China) and `ZAI_API_KEY` (global). In `glm.json`, set `api_key` and optionally `base_url` (default `https://api.z.ai`, use `https://open.bigmodel.cn` for BigModel). Only HTTPS URLs under `z.ai` or `bigmodel.cn` select a fixed endpoint. Claude settings require a matching `env.ANTHROPIC_BASE_URL` and either `ANTHROPIC_AUTH_TOKEN` or `ANTHROPIC_API_KEY` in `env`.

</details>

### Privacy and settings

TokenTray leaves existing credential files intact. Direct online checks send authentication data, including account identifiers where required, to provider services via WinHTTP. Direct quota requests never follow redirects. External CLIs and Harness manage their own requests and login files. WorkBuddy is local only. Some interfaces are internal and may change. The external Antigravity CLI manages its own network and file access.

Theme, language, refresh interval (`refresh_minutes`), quota display mode and disabled providers are saved in `%APPDATA%\token-tray\config.json`. Startup is controlled separately by `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. To opt out before first launch, create the settings file with e.g. `{"disabled_providers":["copilot","glm"]}`. Disabling a provider stops future polls but does not cancel requests already in progress. Keep credential files and session logs out of issues and commits.

Please follow the [security policy](SECURITY.md#reporting-a-vulnerability) to report vulnerabilities privately.

### TokenTray updates and rollback

TokenTray checks GitHub Latest on launch and about every 24 hours, independently of CLI updates. Background errors are silent. Each copy remembers the last version offered under `%LOCALAPPDATA%\TokenTray`. Declining skips further automatic prompts for that version. Right-click **Check for updates** to retry, including a deferred installer migration. Downloads start only after confirmation.

<details>
<summary>Upgrading from v0.2.3 or earlier</summary>

**Upgrading from v0.2.3 or earlier?** Quit the installed app and run the [latest installer](https://github.com/vvv-prog/token-tray/releases/latest/download/token-tray-setup-x64.exe) once. Alternatively, right-click **Check for updates**. Older updaters replace only the EXE. Installed copies ask once more after restart to update the uninstaller and Windows registration. Portable copies need only the first confirmation.

</details>

<details>
<summary>Installer verification, recovery and removal</summary>

**Installed** · The running path, current-user uninstall record and uninstall files must agree. If ownership is unclear, updates stop. TokenTray verifies `token-tray-setup-x64.exe` against `SHA256SUMS-setup.txt` and the GitHub size and SHA-256 digest for the same release. A helper waits for exit, backs up the app, uninstall files and registration under `%LOCALAPPDATA%\TokenTray-update-*`, then runs setup silently. It verifies the installed EXE against the release digest, checks registration and uninstall data, and waits for the new tray to start. Settings, startup and shortcuts are preserved.

If installation, verification or startup fails, the helper attempts to restore the files and registration. Keep the folder shown on failure. Quit all copies, resolve locks and rerun the official full installer. Replacing the EXE alone cannot repair an installation. Compare `Get-FileHash .\token-tray-setup-x64.exe -Algorithm SHA256` with `SHA256SUMS-setup.txt`. To uninstall, quit and use Windows Settings → Apps → Installed apps. User settings, update backups and other copies remain.

</details>

**Portable** · Only `token-tray.exe` and `SHA256SUMS.txt` are downloaded. The verified EXE replaces the running copy in place.

<details>
<summary>Portable verification, rollback and backups</summary>

- TokenTray checks the asset size, GitHub’s SHA-256 digest and `SHA256SUMS.txt`, then verifies the file on disk before launch. Missing or mismatched checksums stop installation.
- The old process waits for the new tray icon and popup to initialize. It attempts rollback if launch fails, readiness takes longer than 12 seconds or the new process exits within 600 ms of signaling readiness. Follow the backup prompt if restoration is blocked. Later failures require manual rollback.
- Each successful update keeps a separate backup beside the executable, for example `token-tray.previous-0.1.0-1234abcd.exe`. Remove unwanted backups after confirming the new version works.

**Update source** is set at build time. The release workflow embeds the publishing GitHub repository’s public HTTPS URL. For local builds, optionally set `repository` under `[package]` in `Cargo.toml` to `https://github.com/OWNER/REPO`. Without a configured repository, local builds display a message and make no update request.

</details>

<details>
<summary>Manual portable update</summary>

1. Download the new `token-tray.exe` and `SHA256SUMS.txt` from this repository’s **Releases** into a temporary folder. Run `Get-FileHash .\token-tray.exe -Algorithm SHA256` there and compare the hash with the checksum. Stop if they differ.
2. Select `Quit` and wait for TokenTray to exit. Rename the portable file to `token-tray.previous.exe` and put the new `token-tray.exe` in its original location.
3. Start the new version and check the menu version and your settings. Keeping the same path preserves startup behavior. Before moving a portable copy, disable startup at the original location. Enable it again after moving.

Settings live outside the program folder. No credentials need to be copied. To roll back, quit the new version and restore the backup under the original filename. If the release notes mention a settings migration, back up `%APPDATA%\token-tray\config.json` before upgrading if it exists.

</details>

### Build

TokenTray uses Rust and native Win32, GDI and DWM. The Windows x64 build is a single executable under 1 MiB.

<details>
<summary>Build, package and test on Windows</summary>

Use stable Rust on Windows x64 (tested with `x86_64-pc-windows-gnu`). Exit an existing copy before rebuilding to the same path.

Windows builds embed the app icon using .NET Framework’s `cvtres.exe` with or without the Windows SDK, or `windres` when `cvtres.exe` is unavailable.

```powershell
cargo fetch --locked --target x86_64-pc-windows-gnu
$env:RUSTFLAGS = "-D warnings"
cargo check --offline --locked
cargo test --offline --locked
cargo build --release --offline --locked
```

Run `./packaging/package.ps1` to download and verify Inno Setup 6.7.3 and generate the installer and two checksum files in `target\release`. Run `./packaging/test.ps1` for isolated installation and removal tests. The portable checksum stays in a single-entry `SHA256SUMS.txt` for existing updaters.

Local builds can contain user paths. Use the release workflow for distribution. A tag matching the package version creates a draft and checks SHA-256 digests for all six assets (both executables, both checksum files, license and dependency notices). Review before publishing.

Run `python .github/check-languages.py` to verify the [Windows language resources](src/i18n/README.md). After packaging, `./packaging/test-languages.ps1` checks all ten installer and removal languages with isolated test identities. [Windows CI](.github/workflows/windows-ci.yml) runs on branch pushes, pull requests and manual dispatch, with read-only repository access. The test artifact includes both x64 executables, separate checksums and notices.

</details>

## Contributors

<a href="https://github.com/vvv-prog"><img src="https://avatars.githubusercontent.com/u/256026992?v=4&amp;s=96" width="48" height="48" alt="vvv-prog" align="middle"></a> &nbsp; **[@vvv-prog](https://github.com/vvv-prog)** · Maintainer

Thanks to everyone who helps improve TokenTray through code, testing, documentation or bug reports.

[Commit history](https://github.com/vvv-prog/token-tray/commits/main/) · [Contributors on GitHub](https://github.com/vvv-prog/token-tray/graphs/contributors)

## Credits and license

Provider discovery and quota queries draw on [Codenotch](https://github.com/vinzdg/codenotch). The Glass layout and animation were inspired by [Oil UI](https://github.com/oil-oil/oil-ui). TokenTray is an independent project. Product names belong to their respective owners and do not imply endorsement.

TokenTray is source-available under the [MIT + NO CLAUDE License](LICENSE) (`MITNC-1.0`). Section 2 excludes Anthropic and the other parties defined there. Independent users can still monitor Claude Code quotas. Redistributors must preserve the required notices and exclusions. See the third-party notices for [Windows](THIRD-PARTY-NOTICES.txt) and [macOS](macos/THIRD-PARTY-NOTICES.txt). The executable embeds both license files. After changing dependencies, run `./.github/notices.ps1 -Write` in PowerShell 7, review the notices and commit them.
