#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO_ROOT="$(cd "$ROOT/.." && pwd)"
APP_DIR="$ROOT/dist/ClawCode.app"
GUI_BIN_SRC="$ROOT/target/release/agy-lite-native"
CLAW_BIN_SRC="$REPO_ROOT/rust/target/release/claw"
LOGO_SRC="$ROOT/bins/agy-lite-native/assets/brand/claw_logo_1024.png"

echo "[1/3] Building claw CLI (release)..."
cd "$REPO_ROOT/rust"
cargo build --release -p rusty-claude-cli

echo "[2/3] Building Claw Code GUI shell (release)..."
cd "$ROOT"
cargo build --release --offline -p agy-lite-native

echo "[3/3] Bundling signed ClawCode.app..."
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

BASE_PNG="$TMP_DIR/base.png"
sips -s format png -z 1024 1024 "$LOGO_SRC" --out "$BASE_PNG" >/dev/null

ICONSET="$TMP_DIR/AppIcon.iconset"
mkdir -p "$ICONSET"
for sz in 16 32 128 256 512; do
  sips -z "$sz" "$sz" "$BASE_PNG" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
  sz2=$((sz * 2))
  sips -z "$sz2" "$sz2" "$BASE_PNG" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$TMP_DIR/AppIcon.icns"

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"
cp "$GUI_BIN_SRC" "$APP_DIR/Contents/MacOS/claw-code-gui"
cp "$CLAW_BIN_SRC" "$APP_DIR/Contents/MacOS/claw"
chmod +x "$APP_DIR/Contents/MacOS/claw-code-gui" "$APP_DIR/Contents/MacOS/claw"
cp "$TMP_DIR/AppIcon.icns" "$APP_DIR/Contents/Resources/AppIcon.icns"

cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Claw Code</string>
  <key>CFBundleDisplayName</key>
  <string>Claw Code</string>
  <key>CFBundleIdentifier</key>
  <string>local.clawcode.gui</string>
  <key>CFBundleVersion</key>
  <string>0.1.357</string>
  <key>CFBundleShortVersionString</key>
  <string>0.1.357</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleExecutable</key>
  <string>claw-code-gui</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.developer-tools</string>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP_DIR"
codesign --verify --deep --strict "$APP_DIR"
echo "Bundled: $APP_DIR"
