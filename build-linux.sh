#!/bin/bash
# Builds Onyx for Linux (x86_64) and makes dist/Onyx-<version>-linux-x86_64.tar.gz:
#   onyx/ (the onyx binary, CEF runtime, ui/) + install.sh
set -euo pipefail
cd "$(dirname "$0")"
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)

cargo build --release
R=target/release

NAME=Onyx-$VERSION-linux-x86_64
OUT=dist/$NAME
rm -rf "$OUT" "$OUT.tar.gz"
mkdir -p "$OUT/onyx"
# Found by name: newer Cargo versions nest build-script folders deeper than older ones.
CEF=$(find "$R/build" -type d -name cef_linux_x86_64 -printf '%T@ %p\n' | sort -rn | head -1 | cut -d' ' -f2-)
[ -n "$CEF" ] || { echo "CEF's runtime folder wasn't found under $R/build"; exit 1; }
cp "$R/onyx" "$OUT/onyx/"
# CEF runtime only: no headers or CMake files.
for f in libcef.so libvk_swiftshader.so libvulkan.so.1 vk_swiftshader_icd.json chrome-sandbox \
         icudtl.dat v8_context_snapshot.bin resources.pak chrome_100_percent.pak chrome_200_percent.pak CREDITS.html; do
  cp "$CEF/$f" "$OUT/onyx/"
done
# CEF ships libcef.so with debug info (1.4 GB); users don't need it.
strip --strip-debug "$OUT/onyx/libcef.so"
cp -r "$CEF/locales" "$OUT/onyx/"
cp -r ui "$OUT/onyx/ui"
echo "$VERSION" > "$OUT/onyx/VERSION"
cp linux/install.sh "$OUT/"
chmod +x "$OUT/install.sh" "$OUT/onyx/onyx"
tar -C dist -czf "$OUT.tar.gz" "$NAME"
ls -la "$OUT.tar.gz"

# The same files as one runnable file: dist/Onyx-<version>-x86_64.AppImage.
# Needs appimagetool (APPIMAGETOOL=path, or on PATH); skipped with a note when it's missing.
TOOL=${APPIMAGETOOL:-$(command -v appimagetool || true)}
if [ -z "$TOOL" ]; then
  echo "appimagetool not found: no AppImage built"
  exit 0
fi
APPDIR=dist/Onyx.AppDir
rm -rf "$APPDIR"
cp -r "$OUT/onyx" "$APPDIR"
cp linux/AppRun "$APPDIR/AppRun"
cp ui/icon.png "$APPDIR/onyx-browser.png"
cp linux/onyx-browser.desktop "$APPDIR/"
# --appimage-extract-and-run: build machines often have no FUSE.
ARCH=x86_64 "$TOOL" --appimage-extract-and-run "$APPDIR" "dist/Onyx-$VERSION-x86_64.AppImage"
rm -rf "$APPDIR"
ls -la "dist/Onyx-$VERSION-x86_64.AppImage"
