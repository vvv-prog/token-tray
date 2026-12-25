#!/bin/sh
# Run from this source tree using sh build.sh
set -eu
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\037%s\037%s' "--remap-path-prefix=$HOME=/user" "--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo" "--remap-path-prefix=$PWD=/src")"
cargo build --release --locked
app="${1:-dist}/TokenTray.app"
if [ -e "$app" ]; then
  echo "Output already exists. Choose another folder with sh build.sh <folder>." >&2
  exit 1
fi
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp Info.plist "$app/Contents/"
cp LICENSE THIRD-PARTY-NOTICES.txt background.sh "$app/Contents/Resources/"
install -m 755 "${CARGO_TARGET_DIR:-target}/release/token-tray-mac" "$app/Contents/MacOS/TokenTray"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict --verbose "$app"
