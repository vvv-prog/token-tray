#!/bin/bash
# Validate locally by default. Only an explicit --upload attaches assets to an empty draft.
set -euo pipefail
[[ $# == 1 || ( $# == 2 && $2 == --upload ) ]] || { echo 'Usage: bash draft-assets.sh DIRECTORY [--upload]' >&2; exit 2; }
root=$(cd "$(dirname "$0")" && pwd)
version=$(plutil -extract CFBundleShortVersionString raw "$root/Info.plist")
tag="macos-v$version"
repo=vvv-prog/token-tray
zip="TokenTray-$version-macos-arm64.zip"
files=("$zip" SHA256SUMS.txt LICENSE THIRD-PARTY-NOTICES.txt)
cd "$1"
test "$(shasum -a 256 "$zip")" = "$(cat SHA256SUMS.txt)"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ditto -x -k "$zip" "$tmp"
app="$tmp/TokenTray.app"
exe="$app/Contents/MacOS/TokenTray"
test -x "$exe"
test "$(lipo -archs "$exe")" = arm64
cmp "$root/Info.plist" "$app/Contents/Info.plist"
codesign --verify --strict --verbose "$app"
for file in LICENSE THIRD-PARTY-NOTICES.txt; do
  cmp "$root/$file" "$file"
  cmp "$file" "$app/Contents/Resources/$file"
done
echo "$tag local assets OK"
[[ ${2:-} == --upload ]] || exit 0

draft=$(gh api "repos/$repo/releases?per_page=100" | jq -er --arg tag "$tag" '
  [.[] | select(.tag_name==$tag and .draft and .prerelease and (.assets|length)==0)]
  | if length==1 then .[0].id else error("Expected one empty prerelease draft") end')
for file in "${files[@]}"; do
  hash=$(shasum -a 256 "$file" | cut -d' ' -f1)
  gh api --method POST -H 'Content-Type: application/octet-stream' \
    "https://uploads.github.com/repos/$repo/releases/$draft/assets?name=$file" --input "$file" |
    jq -e --arg file "$file" --arg hash "sha256:$hash" \
      '.name==$file and .state=="uploaded" and .digest==$hash' >/dev/null
done
gh api "repos/$repo/releases/$draft" | jq -e '.draft and .prerelease and (.assets|length)==4' >/dev/null
