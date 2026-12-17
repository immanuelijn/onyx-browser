#!/bin/bash
# Builds Onyx for Windows (from Linux, with cargo-xwin) and makes:
#   dist/Onyx-<version>.zip        Install-Onyx.cmd + install.ps1 + app/ (Onyx.exe, onyx.dll, CEF runtime, ui/)
#   dist/Onyx-Setup-<version>.exe  one-file installer with an animated setup window: app/ zipped inside installer/
set -euo pipefail
cd "$(dirname "$0")"
export PATH=/usr/lib/llvm-19/bin:$PATH
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
TARGET=target/x86_64-pc-windows-msvc/release

cargo xwin build --release --target x86_64-pc-windows-msvc --lib --features sandbox
CEF=$(ls -d $TARGET/build/cef-dll-sys-*/out/cef_windows_x86_64 | head -1)

OUT=dist/Onyx-$VERSION
rm -rf "$OUT" "$OUT.zip"
mkdir -p "$OUT/app"
# CEF runtime only: no headers, CMake files, import libs or the console bootstrap.
for f in libcef.dll chrome_elf.dll d3dcompiler_47.dll dxcompiler.dll vk_swiftshader.dll vulkan-1.dll \
         vk_swiftshader_icd.json icudtl.dat v8_context_snapshot.bin resources.pak \
         chrome_100_percent.pak chrome_200_percent.pak CREDITS.html; do
  [ -e "$CEF/$f" ] && cp "$CEF/$f" "$OUT/app/"
done
cp -r "$CEF/locales" "$OUT/app/"
# bootstrap.exe is CEF's sandboxed launcher: as Onyx.exe it loads onyx.dll and calls RunWinMain.
cp "$CEF/bootstrap.exe" "$OUT/app/Onyx.exe"
cp "$TARGET/onyx.dll" "$OUT/app/onyx.dll"
# Onyx's own manifest (CEF's, plus per-monitor DPI awareness) so clicks aren't offset on scaled displays.
cp win/Onyx.exe.manifest "$OUT/app/Onyx.exe.manifest"
cp -r ui "$OUT/app/ui"
cp setup/Install-Onyx.cmd setup/install.ps1 "$OUT/"
(cd dist && zip -qr9 "Onyx-$VERSION.zip" "Onyx-$VERSION")

# One-file installer: installer/ embeds app/ as payload.zip and unpacks it itself (installer/src/install.rs).
rm -f installer/payload.zip
(cd "$OUT/app" && zip -qr9 ../../../installer/payload.zip .)
(cd installer && cargo xwin build --release --target x86_64-pc-windows-msvc)
cp installer/target/x86_64-pc-windows-msvc/release/onyx-setup.exe "dist/Onyx-Setup-$VERSION.exe"
ls -la dist/*.zip dist/*.exe
