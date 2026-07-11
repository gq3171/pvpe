#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="$(sed -nE 's/^version = "([^"]+)"/\1/p' Cargo.toml | head -n 1)"
ARCH="${PVPE_ARCH:-$(uname -m)}"
case "$ARCH" in
  arm64|aarch64) ARCH_NAME="arm64" ;;
  x64|x86_64|amd64) ARCH_NAME="x64" ;;
  *) echo "unsupported macOS architecture: $ARCH" >&2; exit 1 ;;
esac

NAME="pvpe-${VERSION}-macos-${ARCH_NAME}"
DIST="$ROOT/dist"
APP="$DIST/Word King.app"
ZIP="$DIST/${NAME}.zip"
ICONSET="$DIST/WordKing.iconset"

echo "==> cargo build --release --locked"
cargo build --release --locked

rm -rf "$APP" "$ICONSET" "$ZIP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$ICONSET"
cp target/release/pvpe "$APP/Contents/MacOS/pvpe"
chmod +x "$APP/Contents/MacOS/pvpe"

# The runtime resolves assets beside the executable, which keeps the same
# layout as the Windows portable build and avoids writable bundle resources.
rsync -a --exclude '_dl/' --exclude 'sprites/adventure_girl/' \
  --exclude 'sprites/p1/' --exclude 'sprites/p2/' \
  assets/ "$APP/Contents/MacOS/assets/"
cp README.md "$APP/Contents/Resources/README.md"
cp assets/CREDITS.md "$APP/Contents/Resources/CREDITS.md"

for size in 16 32 128 256 512; do
  sips -z "$size" "$size" assets/icon.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" assets/icon.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/WordKing.icns"
rm -rf "$ICONSET"

cat >"$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleDisplayName</key><string>Word King</string>
  <key>CFBundleExecutable</key><string>pvpe</string>
  <key>CFBundleIconFile</key><string>WordKing</string>
  <key>CFBundleIdentifier</key><string>cc.oriz.wordking</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Word King</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST

plutil -lint "$APP/Contents/Info.plist"
codesign --force --deep --sign - "$APP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"
shasum -a 256 "$ZIP" >"$DIST/${NAME}.sha256"
echo "macOS package ready: $ZIP"
