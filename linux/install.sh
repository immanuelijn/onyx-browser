#!/bin/sh
# Installs Onyx for this user (no root needed): the app in ~/.local/share/onyx-browser,
# an app-launcher entry, and the `onyx` command in ~/.local/bin.
#   ./install.sh              install or update
#   ./install.sh --uninstall  remove Onyx (your profile in ~/.local/share/Onyx stays)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
dest=$data/onyx-browser
desktop=$data/applications/onyx-browser.desktop
icon=$data/icons/hicolor/256x256/apps/onyx-browser.png
bin=$HOME/.local/bin/onyx

if [ "${1:-}" = "--uninstall" ]; then
  rm -rf "$dest" "$desktop" "$icon"
  [ -L "$bin" ] && rm -f "$bin"
  echo "Onyx removed. Your bookmarks, history and logins are still in $data/Onyx (delete it to remove them)."
  exit 0
fi

if pgrep -f "$dest/onyx" >/dev/null 2>&1; then
  echo "Onyx is running. Close it first, then run this again." >&2
  exit 1
fi

# Copy first, then swap, so a failed copy never leaves a half-installed Onyx.
rm -rf "$dest.new"
cp -r "$here/onyx" "$dest.new"
rm -rf "$dest"
mv "$dest.new" "$dest"

# xdg-open (used by terminal apps on Hyprland and other bare setups) can't read a quoted Exec path,
# so quote it only when it has to be.
case "$dest" in *" "*) exec_path="\"$dest/onyx\"" ;; *) exec_path="$dest/onyx" ;; esac
mkdir -p "$(dirname "$desktop")" "$(dirname "$icon")" "$(dirname "$bin")"
cp "$dest/ui/icon.png" "$icon"
ln -sf "$dest/onyx" "$bin"
cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Onyx
GenericName=Web Browser
Comment=Private web browser
Exec=$exec_path %U
Icon=onyx-browser
Terminal=false
StartupNotify=true
StartupWMClass=onyx
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/http;x-scheme-handler/https;
EOF
command -v update-desktop-database >/dev/null && update-desktop-database "$(dirname "$desktop")" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q "$data/icons/hicolor" 2>/dev/null || true

echo "Onyx $(cat "$dest/VERSION") installed. Open it from your app launcher, or run: onyx"

# Chromium's sandbox needs user namespaces. Most distros (Arch, Fedora, Omarchy) allow them;
# where they're blocked (Ubuntu 24.04+), Chromium uses chrome-sandbox, which must be owned by root.
if ! unshare -Ur true 2>/dev/null; then
  echo
  echo "This system blocks the user namespaces Onyx's sandbox uses. Enable its sandbox helper once with:"
  echo "  sudo chown root:root \"$dest/chrome-sandbox\" && sudo chmod 4755 \"$dest/chrome-sandbox\""
fi
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo "Add ~/.local/bin to your PATH to start Onyx with the onyx command." ;; esac
