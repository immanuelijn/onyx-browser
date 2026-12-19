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
# CEF's build copies its runtime next to the binary; ship only that, no headers or CMake files.
for f in onyx libcef.so libvk_swiftshader.so libvulkan.so.1 vk_swiftshader_icd.json chrome-sandbox \
         icudtl.dat v8_context_snapshot.bin resources.pak chrome_100_percent.pak chrome_200_percent.pak CREDITS.html; do
  cp "$R/$f" "$OUT/onyx/"
done
# CEF ships libcef.so with debug info (1.4 GB); users don't need it.
strip --strip-debug "$OUT/onyx/libcef.so"
cp -r "$R/locales" "$OUT/onyx/"
cp -r ui "$OUT/onyx/ui"
echo "$VERSION" > "$OUT/onyx/VERSION"
cp linux/install.sh "$OUT/"
chmod +x "$OUT/install.sh" "$OUT/onyx/onyx"
tar -C dist -czf "$OUT.tar.gz" "$NAME"
ls -la "$OUT.tar.gz"
