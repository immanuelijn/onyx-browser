#!/bin/bash
# Builds Onyx for macOS. Run it on a Mac:
#   ./build-mac.sh           for this Mac's chip (Apple silicon or Intel)
#   ./build-mac.sh x86_64    for Intel Macs, ./build-mac.sh arm64 for Apple silicon
# Makes dist/Onyx-<version>-mac-<arch>/Onyx.app and dist/Onyx-Setup-<version>-mac-<arch>.zip
# (the animated "Onyx Setup" app with Onyx inside it).
# Needs: Rust (https://rustup.rs), CMake (brew install cmake), Apple's command line tools (xcode-select --install).
set -euo pipefail
cd "$(dirname "$0")"

need() { command -v "$1" >/dev/null || { echo "Onyx: '$1' is missing. $2" >&2; exit 1; }; }
need cargo "Install Rust from https://rustup.rs, then open a new Terminal window."
need cmake "Install it with Homebrew: brew install cmake"
need codesign "Install Apple's command line tools: xcode-select --install"

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
case "${1:-$(uname -m)}" in
  arm64|aarch64) ARCH=arm64; TARGET=aarch64-apple-darwin ;;
  x86_64|intel)  ARCH=x86_64; TARGET=x86_64-apple-darwin ;;
  *) echo "Unknown Mac type '$1': use arm64 or x86_64" >&2; exit 1 ;;
esac
rustup target add "$TARGET" >/dev/null 2>&1 || true

echo "Building Onyx $VERSION for $ARCH..."
# CEF is downloaded to a folder we choose, so we know where its framework is.
export CEF_PATH="$PWD/target/cef"
cargo build --release --target "$TARGET" --features sandbox
CEF=$(find "$CEF_PATH" -maxdepth 2 -type d -name "cef_macos_${TARGET%%-*}" | head -1)
[ -d "$CEF/Chromium Embedded Framework.framework" ] || { echo "Onyx: CEF wasn't found in $CEF_PATH" >&2; find "$CEF_PATH" -maxdepth 3 >&2; exit 1; }
FRAMEWORK="Chromium Embedded Framework.framework"

OUT=dist/Onyx-$VERSION-mac-$ARCH
APP=$OUT/Onyx.app
rm -rf "$OUT"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"

# The app icon, from the 1024 px artwork.
ICONSET=$(mktemp -d)/Onyx.iconset
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
  sips -z $size $size .github/assets/icon.png --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) .github/assets/icon.png --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Onyx.icns"

# plist NAME EXECUTABLE ID KIND: an Info.plist for Onyx (browser), a helper, or Onyx Setup (setup).
plist() {
  local extra="<key>CFBundleIconFile</key><string>Onyx</string>"
  [ "$4" = helper ] && extra="<key>LSUIElement</key><true/>"
  [ "$4" = browser ] && extra="$extra
  <key>NSCameraUsageDescription</key><string>A website you're on wants to use your camera.</string>
  <key>NSMicrophoneUsageDescription</key><string>A website you're on wants to use your microphone.</string>"
  cat <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>$1</string>
  <key>CFBundleDisplayName</key><string>$1</string>
  <key>CFBundleExecutable</key><string>$2</string>
  <key>CFBundleIdentifier</key><string>$3</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>LSEnvironment</key><dict><key>MallocNanoZone</key><string>0</string></dict>
  $extra
</dict></plist>
PLIST
}

# Onyx.app: Onyx's executable, CEF's framework, Onyx's pages and filter lists.
cp "target/$TARGET/release/onyx" "$APP/Contents/MacOS/Onyx"
plist Onyx Onyx app.onyx.browser browser > "$APP/Contents/Info.plist"
cp -R ui "$APP/Contents/Resources/ui"
ditto "$CEF/$FRAMEWORK" "$APP/Contents/Frameworks/$FRAMEWORK"
# CEF runs pages, the GPU and so on in helper apps; Onyx's own executable is every helper
# (main.rs tells them apart by name).
for kind in "" " (GPU)" " (Renderer)" " (Plugin)" " (Alerts)"; do
  name="Onyx Helper$kind"
  id=$(echo "$kind" | tr -d ' ()' | tr '[:upper:]' '[:lower:]')
  helper="$APP/Contents/Frameworks/$name.app"
  mkdir -p "$helper/Contents/MacOS"
  cp "target/$TARGET/release/onyx" "$helper/Contents/MacOS/$name"
  plist "$name" "$name" "app.onyx.browser.helper${id:+.$id}" helper > "$helper/Contents/Info.plist"
done
# Not signed by a registered developer: an ad-hoc signature, which Apple silicon requires to run code.
codesign --force --deep --sign - "$APP"

# Onyx Setup.app: the setup window with Onyx.app's contents inside it.
echo "Building Onyx Setup..."
rm -f installer/payload.zip
(cd "$APP" && zip -qry9 "$OLDPWD/installer/payload.zip" .)
(cd installer && cargo build --release --target "$TARGET")
SETUP="$OUT/Onyx Setup.app"
mkdir -p "$SETUP/Contents/MacOS" "$SETUP/Contents/Resources"
cp "installer/target/$TARGET/release/onyx-setup" "$SETUP/Contents/MacOS/Onyx Setup"
cp "$APP/Contents/Resources/Onyx.icns" "$SETUP/Contents/Resources/"
plist "Onyx Setup" "Onyx Setup" app.onyx.setup setup > "$SETUP/Contents/Info.plist"
codesign --force --sign - "$SETUP"

ZIP=dist/Onyx-Setup-$VERSION-mac-$ARCH.zip
rm -f "$ZIP"
ditto -c -k --keepParent "$SETUP" "$ZIP"
echo
echo "Done:"
echo "  $APP  (run it right away: open \"$APP\")"
echo "  $ZIP  (send this one; open it and run Onyx Setup)"
