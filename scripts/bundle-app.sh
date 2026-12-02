#!/usr/bin/env bash
set -euo pipefail

# Builds the Rust + GPUI release binary and packages dist/gortex-bar.app,
# including the static web/ dashboard export if built (or builds it when
# --build-web is passed or build/web/index.html is missing).

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_NAME="gortex-bar"
BUNDLE_ID="dev.gortex.bar"
VERSION="$(awk -F '"' '/^version =/{print $2; exit}' "$ROOT/Cargo.toml")"
APP_DIR="$ROOT/dist/${APP_NAME}.app"

BUILD_WEB=0
for arg in "$@"; do
  case "$arg" in
    --build-web) BUILD_WEB=1 ;;
  esac
done

if [[ "$BUILD_WEB" -eq 1 || ! -f "$ROOT/build/web/index.html" ]]; then
  if [[ -f "$ROOT/web/package.json" ]]; then
    echo "  Building web/ dashboard submodule…"
    node "$ROOT/scripts/build-web.mjs"
  else
    echo "  Note: web/ submodule not initialized; skipping dashboard export."
    echo "        Run: git submodule update --init --recursive && node scripts/build-web.mjs"
  fi
fi

echo "  Building release binary (${APP_NAME} v${VERSION})…"
cargo build --release --manifest-path "$ROOT/Cargo.toml"

BIN="$ROOT/target/release/${APP_NAME}"
if [[ ! -x "$BIN" ]]; then
  echo "  ✗ Release binary not found at $BIN" >&2
  exit 1
fi

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$BIN" "$APP_DIR/Contents/MacOS/${APP_NAME}"
chmod +x "$APP_DIR/Contents/MacOS/${APP_NAME}"

if [[ -f "$ROOT/assets/icon.icns" ]]; then
  cp "$ROOT/assets/icon.icns" "$APP_DIR/Contents/Resources/icon.icns"
fi

if [[ -d "$ROOT/build/web" ]]; then
  mkdir -p "$APP_DIR/Contents/Resources/build"
  cp -R "$ROOT/build/web" "$APP_DIR/Contents/Resources/build/web"
fi

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleExecutable</key>
  <string>${APP_NAME}</string>
  <key>CFBundleIconFile</key>
  <string>icon.icns</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.developer-tools</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

echo ""
echo "  ✓ Built $APP_DIR"
echo ""
