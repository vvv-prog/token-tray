# macOS development log

## 0.4.15 · build 25 · 2026-12-28 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.15)

- Add a permanent GitHub project entry between update settings and Quit. Bundle the Octicons template mark and license. The entry opens the repository without changing invitation history.
- Reserve one row below Refresh on the quota tab after seven full days and 20 panel openings. After an ignored invitation, allow one more after 60 days. Either the link or the close button permanently dismisses the invitation. No GitHub account lookup, automatic Star or telemetry.
- Store the five invitation fields in local preferences. Add boundary and failure tests, ten translations, accessibility labels and panel shortcuts (Option-Command-G to visit, Option-Command-X to dismiss).

## 0.4.14 · build 24 · 2026-12-28 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.14)

- Restyle the AppKit popover with adaptive navy and pale glass backgrounds, rounded provider and CLI rows, hover feedback, aligned monospaced percentages and mint meters. Remaining quota below 10% uses orange and below 5% uses red. Expired data remains muted. Respect reduced motion and transparency.
- Keep tabs and refresh accessible when the quota list exceeds the display budget. Preserve the scroll position across refreshes. No changes to polling, provider selection or menu bar rotation.
- A desktop shortcut swap stalled inside renamex_np on the UI thread of 0.4.13. Coalesce appearance notifications and run the optional signed-pair exchange in a bounded invocation of the app, outside the main thread. No resident helper. On timeout the prior icon may remain.
- Apple Silicon checks covered 62 tests, the packaged ZIP updater, Clippy, ten languages, panel overflow, settings dismissal, quota rotation and both shortcut variants. Reviewed light and dark AppKit panels with synthetic quota data. The arm64 preview is ad hoc signed without Developer ID or notarization.

## 0.4.13 · build 23 · 2026-12-28 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.13)

- Prefer the Grok credits endpoint for a single compatible xAI file login and reuse an already running local Antigravity CLI service. Check the executable and loopback listener before sending the local token. Keep CLI fallback, HTTP 429 backoff, menu layout, rotation and command output.
- Apple Silicon: 61 tests passed plus the packaged updater test, strict Clippy, ten languages, AppKit settings and rotation, arm64 ZIP, ad hoc signature and checksum checks. No Developer ID or notarization.
- With agy 1.6.4 running, two alternating comparisons of Codex, Kimi and Antigravity reached three ready results in 2437/2804 ms (0.4.12) and 1267/1047 ms (0.4.13). Sampled direct children per cycle fell from one to zero. All four displayed percentages matched the CLI. One reset differed by two seconds across sequential reads. With the service stopped, CLI fallback succeeded and left the service stopped. Grok login and billing tests used fixtures only; no local Grok installation.

## 0.4.12 · build 22 · 2026-12-28 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.12)

- Query Codex and Kimi Code usage over HTTPS with existing file logins on standard configurations. No login renewal or credential writes by TokenTray. Delegate incompatible setups and failed checks to the existing CLI readers. HTTP 429 keeps the previous result stale without immediately starting the CLI. Antigravity and Grok retain their CLI readers.
- Dismiss the transient quota or CLI panel before tracking the settings menu at the button’s screen position. AppKit smoke checks cancel the actual menu and reopen the panel on both tabs. An isolated build with automatic cancellation disabled also passed dismissal by clicks in a separate blank window of the same app on both tabs. Cross-app Finder clicks were inconclusive under automation.
- Apple Silicon, macOS 27.2.1. The direct and CLI paths agreed on labels, displayed percentages, reset times and Codex credit text for one Codex window and two Kimi windows. The installed build also used the Kimi CLI fallback with a shell API-key override.
- Two AppKit refreshes per build in ABBA order with Codex, Kimi Code and Antigravity, using a Finder-like environment without the shell Kimi override. Observed child processes per refresh dropped from three to one. All three results arrived in 2.813 and 2.821 seconds on 0.4.11 and 2.690 and 2.293 seconds on 0.4.12. Network timing varies. Grok was unavailable.
- 57 tests, Clippy, ten languages, rotation, dialogs, ZIP upgrade verification and ad hoc signature checks passed. No Developer ID signature or notarization.

## 0.4.11 · build 21 · 2026-12-28 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.11)

- Embed light glass and dark graphite icons in the executable. An optional desktop launcher follows the running app’s effective appearance. The system icon preference, provider rotation and signed app layout stay unchanged. The Finder icon of the installed bundle itself does not switch.
- Verified on macOS 27.2.1 arm64 with the default icon style. Finder displayed graphite, then glass, then graphite after restoring automatic appearance. Relaunch via the desktop shortcut succeeded. All 52 ordinary tests and the separate archive test passed with the same ZIP reader as 0.4.10.
- Run up to two quota readers at once and display results as they arrive. Coalesce duplicate requests within a batch and discard hidden results. Automatic retries after consecutive failures use 1, 2, 4 and then 6 five-minute ticks per provider. Manual refresh bypasses the delay.
- On Apple Silicon running macOS 27.2.1, an AppKit refresh of Codex, Antigravity and Kimi Code took 6.773 and 4.812 seconds on the serial baseline and 2.843 and 2.959 seconds on this build (ABBA order). All three returned fresh results each time. Grok was unavailable. Backoff was checked with simulated ticks.
- Keep quota providers together above installation-only rows, including while checks are pending or unavailable. CLI Manager keeps its own ordering.
- Choose quota readers by command name so tools anywhere in the catalog can participate in rotation. The AppKit test uses four simulated readings with gaps between tools.
- Detect Kimi Code in its standalone install directory and read available five-hour, weekly and monthly limits using its ephemeral local server. The code share of monthly usage is not a separate quota. Keep stale values gray after failure.
- Kimi Code CLI 2.11.1 on Apple Silicon returned two windows via the refresh button and a directly invoked timer callback. Verified rotation between a synthetic peer and the real Kimi reading. The temporary service exited. All 51 tests, Clippy, ten-language smoke checks and the packaged update test passed. A full five-minute wait and older Kimi versions were not tested.

## 0.4.10 · build 20 · 2026-12-28 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.10)

- Fade the menu bar icon and quota together over 0.28 seconds. Respect Reduce Motion. Align the icons and decimal points with fixed image boxes, tabular digits and a reserved warning slot. The panel and menu bar show one decimal place, retaining <0.1% and >99.9% for near-boundary values.
- The Grok Build CLI installation link in the catalog opens the [official terminal installation instructions](https://docs.grok.com/build/overview#install).
- Rotate the menu bar icon and percentage every five seconds across visible providers with fresh numeric quotas. Each provider shows its lowest remaining window once per cycle. A single provider stays in place. Rotation makes no network requests.
- A live reading below 10% remaining shows an exclamation mark. When all readings expire, the last reading stays gray. Without a reading the menu bar shows just the app icon.
- Local Apple Silicon validation passed 44 tests, the packaged updater and AppKit rotation with three simulated providers. The open panel remained unchanged while the status icon and tooltip switched.

## 0.4.9 · build 19 · 2026-12-27 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.9)

- On startup, manual refresh and the five-minute timer, the panel asks the signed-in Codex CLI for account limits via `account/rateLimits/read`. No prompt is sent. Hidden sources are skipped.
- On failure, show the last successful reading in gray with its original timestamp. If unavailable, use a local record as a stale fallback. Neither triggers a low-quota warning.
- Local Apple Silicon validation with Codex CLI 0.177.3 passed both the AppKit refresh button and the timer callback against live data. The callback was invoked directly. 43 tests and the separate packaged update check passed. Other CLI versions and the second Mac remain unverified.

## 0.4.8 · build 18 · 2026-12-27 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.8)

- Close the menu bar panel before showing an update offer, check result or error. Keep it closed until the dialog is dismissed so the update controls remain accessible.

## 0.4.7 · build 17 · 2026-12-27 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.7)

- Close the panel when clicking elsewhere on the macOS menu bar, including empty space. The TokenTray button still toggles the panel. Mouse checks run only while it is open.

## 0.4.6 · build 16 · 2026-12-27 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.6)

- The menu bar keeps the last quota in gray when no current reading is available. Hover to see the source, quota window and last update time in your chosen language. A stale quota stays clickable and never triggers the low-quota warning.
- The menu bar changes at the 15-minute freshness limit or the quota reset, without an extra network request. New readings restore the normal appearance. Hiding a source clears its saved value.

## 0.4.5 · build 15 · 2026-12-27 · [preview](https://github.com/vvv-prog/token-tray/releases/tag/macos-v0.4.5)

- Ported the Mac changes from 30d7783 to 7f04d94. The Mac crate embeds its own ten-language catalog and keeps existing manual choices. Explicit Chinese scripts take precedence over region. Taiwan, Hong Kong and Macao default to Traditional Chinese. Other Chinese locales default to Simplified Chinese. Portuguese uses Brazilian translations.
- Menu, quota panel, CLI management, prompts, update progress and human-readable CLI text follow the selected language. Machine output, stored receipts and command syntax remain compatible. Technical diagnostics may retain their source language.
- Added AppKit control sizing, isolated menu switching, preference restart checks and a timeout recovery test. The local arm64 run passed 36 tests, Clippy and the separate packaged updater check.
- Mac development uses local validation. Run hosted Mac CI manually only for Mac work developed on Windows. A matching macos-v tag creates an empty prerelease draft on Linux. Attach the verified package with draft-assets.sh. The draft does not change Latest.
- Apple Silicon, macOS 13+. Ad hoc signature only. No Developer ID or notarization. Additional display scales, live Grok and Antigravity accounts, login scheduling and notification delivery remain unverified.
