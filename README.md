<p align="center">
  <img src=".github/assets/banner.png" alt="TruePrivacy: a private browser for Windows that blocks ads, trackers and fake sites. Written in Rust." width="100%">
</p>

<h3 align="center">Private by default. Quiet by design.</h3>

<p align="center">
  TP is a small, dark, Chromium-powered browser with its own interface.<br>
  No accounts. No telemetry. No Google search.
</p>

<p align="center">
  <a href="https://github.com/immanuelijn/trueprivacy/raw/main/download/TP-Setup-0.3.0.exe"><img src="https://img.shields.io/badge/Download_for_Windows-0A84FF?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows"></a>
</p>

<br>

<p align="center">
  <img src=".github/assets/showcase.png" alt="TP showing DuckDuckGo results, with three tabs open" width="100%">
</p>

<p align="center">
  <img src=".github/assets/features.png" alt="Fake-site warnings, Shields with 173,117 filter rules, and zero telemetry" width="100%">
</p>

<p align="center">
  <img src=".github/assets/newtab.png" alt="TP's new tab page: a wave wallpaper, a clock, a glass search box and shortcuts" width="100%">
</p>

<p align="center">
  <img src=".github/assets/themes.png" alt="Ten wave wallpapers: Midnight, Graphite, Ocean, Aurora, Ember, Orchid, Lagoon, Citrus, Blush and Mist" width="100%">
</p>

## Install

1. Download **[TP-Setup-0.3.0.exe](https://github.com/immanuelijn/trueprivacy/raw/main/download/TP-Setup-0.3.0.exe)** (198 MB) and run it.
2. If Windows shows a blue SmartScreen warning, click **More info → Run anyway**. It appears because TP isn't code-signed.

TP installs to `%LOCALAPPDATA%\Programs\TP` and adds Desktop and Start-menu shortcuts. It doesn't need admin rights. Running setup again updates TP and keeps your logins.

## What TP does

|  |  |
|---|---|
| **Search** | DuckDuckGo, in its dark theme. Type words to search, or an address to go there. |
| **Shields** | Blocks ads and trackers before they load, and hides the ones that come from the page itself, like DuckDuckGo's "Upgrade to our browser" popup. Uses [adblock-rust](https://github.com/brave/adblock-rust) with EasyList, EasyPrivacy and uBlock Origin's filters (173,117 rules). |
| **New tab** | A clock, a glass search box, shortcuts, and ten wave wallpapers or your own photo (Customize, top right). Shortcuts are letter tiles, so the new tab page contacts no website. |
| **Fake-site warnings** | Opening a lookalike of a popular site, like `cgatgpt.com` or `paypa1.com`, shows *"Did you mean chatgpt.com?"* before the page loads. |
| **Cookies** | Third-party cookies are blocked; first-party cookies are kept, so you stay logged in. |
| **WebRTC** | Sites can't see your local network address. |
| **Downloads** | Saved straight to your Downloads folder, never overwriting an existing file. |
| **DevTools** | F12, Ctrl+Shift+I, the `<>` button or right-click → Inspect. |
| **Telemetry** | None. TP has no accounts, sync or usage stats. Your profile lives in `%LOCALAPPDATA%\TP\profile`. |

### Shortcuts

| Keys | Action |
|---|---|
| Ctrl+T / Ctrl+W | New tab / close tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+L or Alt+D | Address bar |
| F5 or Ctrl+R | Reload |
| Alt+← / Alt+→ | Back / forward |
| F12 or Ctrl+Shift+I | DevTools |
| Ctrl+P | Print |

## How it's built

TP is written in Rust on top of the [Chromium Embedded Framework](https://github.com/chromiumembedded/cef) through [cef-rs](https://github.com/tauri-apps/cef-rs). Chromium only renders pages; TP draws every part of the window itself: tabs, address bar, new tab page and warnings.

```
src/
  app.rs        startup, CEF settings, privacy preferences
  browser.rs    window layout, tabs, commands from the toolbar
  client.rs     CEF callbacks: navigation, Shields, downloads, keys, popups
  shields.rs    ad/tracker blocking and lookalike-domain detection
ui/             TP's own pages: toolbar, new tab, warning, wallpapers, icon, filter lists
tools/          update-lists.py: refreshes the bundled filter lists
setup/          install.ps1 and Install-TP.cmd
installer/      TP-Setup.exe: one file with TP inside
download/       TP-Setup.exe (stored with Git LFS)
package.sh      builds TP-<version>.zip and TP-Setup-<version>.exe
```

### Build from source

TP is cross-compiled for Windows from Linux with [cargo-xwin](https://github.com/rust-cross/cargo-xwin). It needs Rust, clang 19 or newer, cmake, ninja and zip.

```bash
cargo install cargo-xwin
```

```bash
./package.sh
```

The builds land in `dist/`. CEF itself (about 400 MB) is downloaded automatically on the first build.

On Linux, `cargo build` and `cargo test` run TP natively, which is handy for development.

To refresh the filter lists before a release, run `python3 tools/update-lists.py`.

## Not there yet

Bookmarks · History · Settings page · Find in page (Ctrl+F) · Zoom · Filter-list auto-updates · Reopen closed tab · YouTube video ads (they need uBlock's scriptlets) · Chrome Web Store extensions

## Credits

Filter lists: [EasyList and EasyPrivacy](https://easylist.to) (GPLv3 / CC BY-SA 3.0) and [uBlock Origin's filters](https://github.com/uBlockOrigin/uAssets) (GPLv3). Blocking engine: [adblock-rust](https://github.com/brave/adblock-rust) (MPL-2.0). Browser engine: [CEF](https://github.com/chromiumembedded/cef) (BSD) and Chromium.

<br>

<p align="center">
  <img src=".github/assets/icon.png" width="96" alt="TP icon"><br>
  <sub>TruePrivacy · made for two</sub>
</p>
