<p align="center">
  <img src=".github/assets/banner.png" alt="Onyx: a private browser for Windows, Mac and Linux that blocks ads, trackers, YouTube ads and fake sites. Written in Rust." width="100%">
</p>

<h3 align="center">Private by default. Quiet by design.</h3>

<p align="center">
  Onyx is a small, dark, Chromium-powered browser with its own interface.<br>
  No accounts. No telemetry. No Google search.
</p>

<p align="center">
  <a href="https://github.com/immanuelijn/onyx-browser/releases/latest/download/Onyx-Setup-1.2.1.exe"><img src="https://img.shields.io/badge/Download_for_Windows-0A84FF?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows"></a>
  <a href="#mac"><img src="https://img.shields.io/badge/Mac-download-3a3a3c?style=for-the-badge&logo=apple&logoColor=white" alt="Mac: download"></a>
  <a href="#linux"><img src="https://img.shields.io/badge/Linux-download-3a3a3c?style=for-the-badge&logo=linux&logoColor=white" alt="Linux: download"></a>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/v1.2.1-The_Release-d6a748?style=for-the-badge" alt="Version 1.2.1, The Release"></a>
  <a href="promo/onyx-promo.mp4"><img src="https://img.shields.io/badge/Watch_the_film-43_s-d6a748?style=for-the-badge&logo=youtube&logoColor=white" alt="Watch the 43 second promo film"></a>
</p>

<br>

<p align="center">
  <img src=".github/assets/showcase.png" alt="Onyx's new tab page with a sidebar, bookmarks bar, Shields stats and a speed dial with site icons" width="100%">
</p>

<p align="center">
  <img src=".github/assets/panel.png" alt="History open in a side panel next to the page" width="100%">
</p>

<p align="center">
  <img src=".github/assets/menu.png" alt="Onyx's main menu with icons and zoom controls" width="100%">
</p>

<p align="center">
  <img src=".github/assets/simple.png" alt="Simple mode: the classic new tab with a clock, search box and letter shortcuts" width="100%">
</p>

<p align="center">
  <img src=".github/assets/features.png" alt="Fake-site warnings, Shields with 175,560 filter rules, and zero telemetry" width="100%">
</p>

<p align="center">
  <img src=".github/assets/newtab.png" alt="The Customize panel: wallpapers, accent colors, clock and widget switches" width="100%">
</p>

<p align="center">
  <img src=".github/assets/settings.png" alt="Onyx settings: search engine, startup, Shields and privacy" width="100%">
</p>

<p align="center">
  <img src=".github/assets/themes.png" alt="Ten wave wallpapers: Midnight, Graphite, Ocean, Aurora, Ember, Orchid, Lagoon, Citrus, Blush and Mist" width="100%">
</p>

## Install

<p align="center">
  <img src=".github/assets/setup.png" alt="Onyx Setup: an animated window with the Onyx logo in focus brackets and an Install button" width="100%">
</p>

### Windows

Windows 10 or 11, 64-bit (x64). Windows 7, 8 and 32-bit Windows are not supported: Onyx runs on Chromium 158, which needs Windows 10. On Windows on ARM, Onyx runs through Windows' built-in x64 emulation.

1. Download **[Onyx-Setup-1.2.1.exe](https://github.com/immanuelijn/onyx-browser/releases/latest/download/Onyx-Setup-1.2.1.exe)** (192 MB) and run it.
   SHA-256: `b28730b489432e21c55fe164b915416b331c77feb80da3f0d6a46849b269617b`
2. Windows SmartScreen will probably show a blue "Windows protected your PC" warning: click **More info → Run anyway**. It appears for every new app that isn't code-signed with a paid certificate; Onyx isn't, yet.
3. Click **Install Onyx**, then **Open Onyx**.

Onyx installs to `%LOCALAPPDATA%\Programs\Onyx` and adds Desktop and Start-menu shortcuts. It doesn't need admin rights. Running setup again updates Onyx and keeps your logins.

Setup uses Windows' built-in WebView2 for its window. On the rare PC without it, setup installs Onyx without a window and opens it.

**Coming from TP?** Setup removes the old TP app and shortcut. On first start, Onyx moves your TP profile (logins, cookies, wallpaper) to `%LOCALAPPDATA%\Onyx`.

### Mac (early)

The Mac version is early: it builds, but hasn't been tried on a real Mac yet. It needs macOS 13 Ventura or newer (Onyx's Chromium 158 engine doesn't run on older versions). Download the zip for your Mac:

- **Apple silicon** (M1 and newer): [Onyx-Setup-1.2.1-mac-arm64.zip](https://github.com/immanuelijn/onyx-browser/releases/latest/download/Onyx-Setup-1.2.1-mac-arm64.zip)
- **Intel:** [Onyx-Setup-1.2.1-mac-x86_64.zip](https://github.com/immanuelijn/onyx-browser/releases/latest/download/Onyx-Setup-1.2.1-mac-x86_64.zip)

(Not sure which? Apple menu → About This Mac: "Chip" means Apple silicon, "Processor" means Intel.)

The zips are built by GitHub's Macs when the repo owner runs **Actions → Release Onyx → Run workflow**, which publishes the Windows installer and both Mac zips to the [latest release](https://github.com/immanuelijn/onyx-browser/releases/latest). To build it yourself on a Mac, install [Rust](https://rustup.rs), CMake (`brew install cmake`) and Apple's command line tools (`xcode-select --install`), then run `./build-mac.sh`.

Open the zip and run **Onyx Setup**. Onyx isn't signed by a registered Apple developer, so the first time macOS refuses to open it: on macOS 15 and newer, go to **System Settings → Privacy & Security** and click **Open Anyway**; on older versions, right-click Onyx Setup and choose **Open**. Setup puts Onyx in your Applications folder, and Onyx itself then opens normally.

On a Mac, shortcuts use ⌘ where Windows uses Ctrl (⌘T, ⌘W, ⌘L…), back and forward are ⌘[ and ⌘], and the window has the usual red, yellow and green buttons. Profile: `~/Library/Application Support/Onyx`.

### Linux

For 64-bit Linux with glibc 2.35 or newer: Arch and Arch-based setups like Omarchy, Fedora, Debian 12, Ubuntu 22.04 and newer. Onyx runs natively on Wayland (Hyprland, GNOME, KDE) and on X11, and picks the right one itself.

Download **[Onyx-1.2.1-linux-x86_64.tar.gz](https://github.com/immanuelijn/onyx-browser/releases/latest/download/Onyx-1.2.1-linux-x86_64.tar.gz)**, then:

```bash
tar xzf Onyx-*-linux-x86_64.tar.gz
```

```bash
Onyx-*-linux-x86_64/install.sh
```

No root needed: Onyx goes in `~/.local/share/onyx-browser`, with an app-launcher entry and the `onyx` command in `~/.local/bin`. Run `install.sh` from a newer download to update, and `install.sh --uninstall` to remove Onyx (your profile stays). Profile: `~/.local/share/Onyx`.

**AppImage.** One file, nothing to install: download `Onyx-<version>-x86_64.AppImage` from the [latest release](https://github.com/immanuelijn/onyx-browser/releases/latest), make it executable (`chmod +x Onyx-*.AppImage`) and run it. It needs user namespaces for the sandbox, so on Ubuntu 24.04 and newer use the `.tar.gz` above. "Make default" needs the installed version.

Saved passwords go in your desktop's keyring through the Secret Service (GNOME Keyring, KWallet, KeePassXC). On a bare window manager such as Hyprland without one, install and start `gnome-keyring` first, or Onyx can't save passwords. If your system blocks the user namespaces Chromium's sandbox uses (Ubuntu 24.04 and newer do), `install.sh` prints the one `sudo` command that enables Onyx's sandbox helper instead. Onyx never runs without its sandbox.

Updates aren't automatic on Linux yet: the new tab page shows an Update button when there's a new version.

### Android

For Android 10 or newer. The APK isn't published yet; until then, [build it yourself](mobile/STORES.md#building). Open the APK on your phone. Android asks once whether your browser may install apps: allow it, then tap **Install**.

The phone app is smaller than desktop Onyx. It has tabs, private tabs, bookmarks, history, downloads, find in page and Shields (ads, trackers, cookie notices, fake-site warnings, secure connections first, clean links). It shows pages with Android's own WebView, so keep **Android System WebView** up to date. It doesn't have the YouTube ad blocker, saved passwords, extensions, proxies or fingerprint protection, and it doesn't update itself: come back here for new versions.

### iPhone and iPad

The app is in [mobile/ios](mobile/ios), made for the App Store. It isn't there yet: [mobile/STORES.md](mobile/STORES.md) has the steps. Apple only allows browsers built on WebKit in its store, so it's a separate app from desktop Onyx.

## What Onyx does

### Privacy and Shields

|  |  |
|---|---|
| **Ad and tracker blocking** | Blocked before they load, or hidden on the page. [adblock-rust](https://github.com/brave/adblock-rust) with EasyList, EasyPrivacy and uBlock Origin's filters (175,560 rules). |
| **Not detected** | Sites that check "did my ad script load?" get harmless stand-ins (Google Ads, Tag Manager, Analytics, Amazon, IMA video ads) served from memory, and uBlock Origin's anti-adblock rules run on the sites that need them, with Onyx's own scriptlets. Some sites still detect blocking; those need a site-specific rule. |
| **YouTube ads** | Onyx removes ad data from YouTube's player responses, hides ad slots and skips any ad that still plays. |
| **Cookie notices** | uBlock Origin's cookie-notice list hides most "Accept cookies" banners. |
| **Fingerprinting protection** | Canvas, WebGL, audio and CPU-core values get small made-up changes, different per site and per session, so trackers can't recognize your computer. |
| **Shields panel** | Click the shield to turn Shields off for one site, see what was blocked on the page, block a site's scripts, have Onyx forget a site when you close it, or clear its data. |
| **Shields stats** | Trackers and ads blocked, bandwidth saved and time saved, on the new tab page. Bandwidth and time are estimates (50 KB and 50 ms per block). |
| **Tracking parameters** | `utm_*`, `fbclid`, `gclid` and similar are removed from links before the page loads. |
| **Global Privacy Control** | Sends `Sec-GPC: 1` and sets `navigator.globalPrivacyControl`, telling sites not to sell your data. |
| **Private tabs** | Ctrl+Shift+N. Nothing is saved: cookies, cache and history are kept in memory and dropped when the last private tab closes. |
| **Fake-site warnings** | Opening a lookalike like `cgatgpt.com` or `paypa1.com` shows *"Did you mean chatgpt.com?"* before the page loads. |
| **Passwords** | Onyx offers to save passwords after you sign in and fills them when you click a login field. Encrypted by Windows (DPAPI), your Mac's Keychain or your Linux keyring, only offered on the site they belong to, managed in Settings → Passwords. |
| **Safe downloads** | Programs, scripts and web pages ask where to save them first; a page can't flood you with files. |
| **Cookies** | Third-party cookies are blocked; first-party cookies are kept, so you stay logged in. |
| **WebRTC** | Sites can't see your local network address. |
| **Clear site data** | Deletes one site's cookies and the cache from the ⋯ menu or Settings. |
| **Update check** | Once a day Onyx asks GitHub for the latest version and shows an **Update** button on the new tab page when there's a new one; Settings → About shows the status and has Check now. GitHub sees your IP address and nothing else. Turn it off in Settings → About. |
| **Telemetry** | None. No accounts, sync or usage stats. Your profile lives in `%LOCALAPPDATA%\Onyx\profile`. |

### Tabs and browsing

|  |  |
|---|---|
| **Search engines** | DuckDuckGo (default), Brave Search, Startpage, Mojeek or Ecosia. Never Google. |
| **Address bar** | Suggestions as you type: your search, live suggestions from your engine (fetched with no cookies; switch off in Settings), and matching bookmarks and visited sites. Autocompletes sites you've visited. Shows "Not secure" on http pages. |
| **Tabs** | Drag to reorder, pin, mute, duplicate, close others or close to the right (right-click a tab). |
| **Sound indicator** | Tabs playing audio show a speaker; click it to mute. Works for video, audio and Web Audio. |
| **Sidebar** | Home, bookmarks, history, downloads, your own pinned sites, private tab and settings. Bookmarks, history and downloads open in a side panel next to the page. |
| **Bookmarks bar** | Your bookmarks with their site icons under the address bar. Hide it from the ⋯ menu or Settings. |
| **Menus** | Onyx's own main, tab, Shields and bookmark menus with icons and zoom controls. |
| **Reopen closed tab** | Ctrl+Shift+T brings back the last closed tab. |
| **Session restore** | Your tabs come back next time you open Onyx (switch to a blank new tab page in Settings). |
| **Close all tabs?** | Closing a window with several tabs asks first, with "Don't ask me again". |
| **Migrate from another browser** | On first start Onyx finds Chrome, Edge, Brave, Opera, Opera GX, Vivaldi, Chromium or Firefox and offers to bring over their bookmarks, history and saved passwords. Run it again any time from Settings. Passwords from the Chromium browsers are decrypted on your own computer (DPAPI on Windows, your Keychain on macOS) and re-encrypted by Onyx; Chrome's newest app-bound passwords and Firefox passwords stay put, and cookies and extensions aren't moved. |
| **Migrate from a Google account** | Settings → Migrate → From your Google account: pick the passwords file you exported from Google Password Manager and your Google Takeout download — the **.zip** itself (Onyx reads Bookmarks.html and BrowserHistory.json out of it), or those files unzipped. Onyx brings in your passwords (encrypted as it saves them), bookmarks and history. Google doesn't let other browsers sign in to fetch them, so it works from these files. Cookies and live login sessions can't come over: browsers encrypt those to themselves. |
| **Find in page** | Ctrl+F, with a match counter. F3 / Shift+F3 for next and previous. |
| **Zoom** | Ctrl+= / Ctrl+- / Ctrl+0. A chip shows the zoom level and resets it. |
| **Full screen** | F11 hides the toolbar. |
| **Right-click** | Onyx-styled menu: open link in a new or private tab, copy link address, open image in a new tab, search the selection. |
| **Popups** | Links that open new windows open as tabs next to the page that opened them. |
| **Window** | Remembers its size and whether it was maximized. |
| **DevTools** | F12, Ctrl+Shift+I, View source (Ctrl+U), or right-click → Inspect. |

### Pages

|  |  |
|---|---|
| **New tab** | Ten wave wallpapers (Graphite by default) or your own photo, with dim and blur sliders. Moving waves, a greeting, a 12/24-hour clock with optional seconds, accent colors, and switches for the search box, stats and shortcuts. |
| **Speed dial** | Up to 12 sites with their real icons, plus a Suggestions row from sites you visit. Icons are saved from the site's own favicon when you visit it, so the new tab page contacts no website. Clear them in Settings. |
| **Simple mode** | One switch in Settings → Appearance (or the ⋯ menu) brings back the classic layout: no sidebar or bookmarks bar, a big clock and letter shortcuts. |
| **History** | `onyx://history`, grouped by day, searchable, with delete and clear all. |
| **Bookmarks** | Ctrl+D or the star. Listed at `onyx://bookmarks`. |
| **Downloads** | `onyx://downloads` with progress and Show in folder. Files go to your Downloads folder, never overwriting an existing file. |
| **Settings** | `onyx://settings`: search engine, startup, passwords, Shields, sites with Shields off, accent color, Reduced animations, privacy actions and keyboard shortcuts. |

### Shortcuts

| Keys | Action |
|---|---|
| Ctrl+T / Ctrl+W | New tab / close tab |
| Ctrl+Shift+N | New private tab |
| Ctrl+Shift+T | Reopen closed tab |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 … Ctrl+8 / Ctrl+9 | Go to tab / last tab |
| Ctrl+L, Alt+D or F6 | Address bar |
| F5 or Ctrl+R | Reload |
| Ctrl+F5 or Ctrl+Shift+R | Reload without cache |
| Alt+← / Alt+→ / Alt+Home | Back / forward / home |
| Ctrl+F, F3, Shift+F3 | Find, next, previous |
| Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / out / reset |
| Ctrl+D | Bookmark page |
| Ctrl+H / Ctrl+J / Ctrl+Shift+O | History / downloads / bookmarks |
| Ctrl+Shift+Del | Clear browsing data |
| F11 | Full screen |
| F12 or Ctrl+Shift+I | DevTools |
| Ctrl+U / Ctrl+P | View source / print |

## How it's built

Onyx is written in Rust on top of the [Chromium Embedded Framework](https://github.com/chromiumembedded/cef) through [cef-rs](https://github.com/tauri-apps/cef-rs). Chromium only renders pages; Onyx draws every part of the window itself: tabs, address bar, menus, new tab page, settings and warnings.

```
src/
  app.rs        startup, CEF settings, privacy preferences, profile migration
  browser.rs    window layout, tabs, session, commands from Onyx's pages
  client.rs     CEF callbacks: navigation, Shields, downloads, keys, popups
  menus.rs      main, tab, Shields, bookmark, saved-login and right-click menus
  migrate.rs    bookmarks, history and passwords from other browsers
  passwords.rs  saved passwords (DPAPI on Windows, Keychain on macOS, Secret Service on Linux)
  default_browser.rs  Settings → Make default (Windows, Linux)
  login.js      notices logins and login fields, for the password manager
  scriptlets.js Onyx's own scriptlets for uBlock Origin's anti-adblock rules
  redirects.js  harmless stand-ins for blocked ad scripts
  mac.rs        macOS: the app object CEF needs, and the menu bar
  renderer.rs   scripts that run before page scripts (GPC, YouTube, sound)
  audio.js      reports when a page plays sound, for the tab speaker
  shields.rs    blocking, link cleaning, per-site settings, lookalike detection
  store.rs      history, window size, stats and site icon files in the profile
  youtube.js    Onyx's YouTube ad remover
ui/             Onyx's own pages: toolbar, sidebar, menu, new tab,
                history/bookmarks/downloads, settings, warning, icons.js,
                wallpapers, filter lists
tools/          update-lists.py: refreshes the bundled filter lists
setup/          install.ps1 and Install-Onyx.cmd (for the zip download)
installer/      Onyx Setup: one file with Onyx inside and an animated window
                (ui.html in WebView2 / WebKit; install.rs does the work)
download/       the Windows installer (Git LFS); downloads are served from Releases
package.sh      builds Onyx-<version>.zip and Onyx-Setup-<version>.exe (from Linux)
build-mac.sh    builds Onyx.app and Onyx Setup for macOS (on a Mac, or by the Mac workflow)
build-linux.sh  builds Onyx-<version>-linux-x86_64.tar.gz (linux/install.sh inside)
```

### Build from source

Onyx is cross-compiled for Windows from Linux with [cargo-xwin](https://github.com/rust-cross/cargo-xwin). It needs Rust, clang 19 or newer, cmake, ninja and zip.

```bash
cargo install cargo-xwin
```

```bash
./package.sh
```

The builds land in `dist/`. CEF itself (about 400 MB) is downloaded automatically on the first build.

On Linux, `cargo build` and `cargo test` run Onyx natively, and `./build-linux.sh` makes the Linux tarball (it needs cmake and ninja too).

To refresh the filter lists before a release, run `python3 tools/update-lists.py`.

## Not there yet

Filter-list auto-updates (lists update with each release) · Chrome Web Store extensions · Sync between PCs · A tested Mac build

## Status and testing

Onyx is built and tested on Linux, where its unit tests and scripted checks drive the real browser (tabs, Shields, migration, passwords). Windows builds are cross-compiled from Linux and used day to day on Windows by the people who make Onyx. Use it, and [open an issue](https://github.com/immanuelijn/onyx-browser/issues) when something breaks: say what you did, what happened, and your Windows version.

## Built with AI

A large part of Onyx (most of its Rust code, the interface, the installers, the build scripts and these docs) was written by Claude, Anthropic's AI model, in Claude Code sessions. immanuelijn designed the browser, directed the work, tested it and decides what ships. Commits that Claude helped write carry a `Co-Authored-By: Claude` line, so the history shows which changes those are.

AI-written code can contain mistakes like any other code. Onyx is open source so anyone can read and check it; please report security problems as [SECURITY.md](SECURITY.md) describes.

## License

Onyx is **open source** under the [GNU General Public License v3.0 or later](LICENSE). You may use, study, change and share it, including your own builds, as long as what you share stays under the GPL with its source code available. Improvements are welcome as pull requests.

What Onyx does and doesn't do with data: [PRIVACY.md](PRIVACY.md). Licences in the phone apps: [mobile/LICENCES.md](mobile/LICENCES.md).

The bundled filter lists (EasyList, EasyPrivacy, uBlock Origin) are GPLv3 and Brave's adblock resources are MPL-2.0; they keep their own licenses, as do CEF and Chromium (BSD-style, listed in CREDITS.html next to Onyx.exe) and the Rust libraries Onyx uses (mostly MIT or Apache-2.0, listed in Cargo.lock).
