#!/bin/sh
# Each run owns one defaults suite and an empty home. Never launch a real updater.
set -eu
exe=${1:-dist/TokenTray.app/Contents/MacOS/TokenTray}
tmp=$(mktemp -d)
export TOKENTRAY_SMOKE_ID=$$
suite="io.github.vvv-prog.TokenTray.smoke.$$"
cleanup() {
    defaults delete "$suite" >/dev/null 2>&1 || :
    rm -rf "$tmp"
}
trap cleanup EXIT
smoke() {
    HOME="$tmp" CODEX_HOME="$tmp/.codex" "$exe" --smoke "$@" > "$tmp/result"
    grep -q '^AppKit menu OK' "$tmp/result"
    grep '^locale ' "$tmp/result"
}
# The switch test restores the original selection through the actual menu action.
defaults write "$suite" TokenTrayLanguage -int 6
smoke --test-settings --test-language-switch --test-update-dialog -AppleInterfaceStyle Dark \
    -Codex YES -Grok YES -Antigravity YES -kimi YES -cursor-agent YES -gemini-api YES
grep -Fx "Update dialogs OK" "$tmp/result"
test "$(grep -Fxc "Settings menu tracked without popover" "$tmp/result")" = 2
grep -Fx "Settings dismissal and reopen OK" "$tmp/result"
grep -Fx "Quota rows precede installation status OK" "$tmp/result"
grep -Fx "Menu bar quota rotation OK" "$tmp/result"
grep '^Language ' "$tmp/result"
smoke -AppleLanguages '(ja)' -AppleInterfaceStyle Light
grep -q '^locale 6 / Verfügbar$' "$tmp/result"
defaults delete "$suite" TokenTrayLanguage
check() {
    smoke -AppleLanguages "($1)"
    grep -Fxq "locale 0 / $2" "$tmp/result"
}
check zh-Hant-HK 剩餘額度
check zh-Hans-CN 剩余额度
check ja-JP 残り
check it-IT Remaining
