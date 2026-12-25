#!/bin/sh
# Optional per-user check, managed explicitly by the owner of this Mac.
set -eu
umask 077
label=io.github.vvv-prog.TokenTray.check
domain=gui/$(id -u)
agent="$HOME/Library/LaunchAgents/$label.plist"
app=$(cd "$(dirname "$0")/../.." && pwd -P)
exe="$app/Contents/MacOS/TokenTray"
case "${1:-}" in
    remove)
        test -f "$agent" && test ! -L "$agent" || { echo 'No installed agent'; exit 1; }
        test "$(plutil -extract Label raw "$agent")" = "$label"
        test "$(plutil -extract ProgramArguments.0 raw "$agent")" = "$exe"
        test "$(plutil -extract ProgramArguments.1 raw "$agent")" = "--scheduled-check"
        if launchctl print "$domain/$label" >/dev/null 2>&1; then
            if launchctl print "$domain/$label" | grep -q 'state = running'; then
                echo 'Background check in progress. Try again when it finishes.' >&2
                exit 1
            fi
            launchctl bootout "$domain/$label"
        fi
        rm "$agent"
        exit 0 ;;
    install|preview) ;;
    *) echo 'Usage: sh background.sh preview|install|remove' >&2; exit 2 ;;
esac
test -x "$exe"
if [ "$1" = install ]; then
    case "$app" in
        "/Applications/TokenTray.app"|"$HOME/Applications/TokenTray.app") ;;
        *) echo 'Move TokenTray.app to Applications before installing.' >&2; exit 1 ;;
    esac
    if [ -e "$agent" ] || launchctl print "$domain/$label" >/dev/null 2>&1; then
        echo 'A TokenTray check is already configured. Nothing changed.' >&2
        exit 1
    fi
    mkdir -p "$HOME/Library/LaunchAgents"
fi
tmp=$(mktemp "${TMPDIR:-/tmp}/tokentray.XXXXXXXX")
trap 'rm -f "$tmp"' EXIT
plutil -create xml1 "$tmp"
plutil -insert Label -string "$label" "$tmp"
plutil -insert ProgramArguments -json '[]' "$tmp"
plutil -insert ProgramArguments.0 -string "$exe" "$tmp"
plutil -insert ProgramArguments.1 -string '--scheduled-check' "$tmp"
plutil -insert StartCalendarInterval -json '[{"Minute":0},{"Minute":30}]' "$tmp"
plutil -insert RunAtLoad -bool true "$tmp"
plutil -insert LowPriorityIO -bool true "$tmp"
plutil -lint "$tmp" >/dev/null
if [ "$1" = preview ]; then cat "$tmp"; exit 0; fi
(set -C; cat "$tmp" > "$agent")
if ! launchctl bootstrap "$domain" "$agent"; then
    rm "$agent"
    exit 1
fi
echo 'Background checks registered. Turn on automatic CLI updates in TokenTray to use them.'
