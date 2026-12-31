# Changelog

## Phones 1.0.0

- **Onyx for Android**: a separate app with tabs, private tabs, bookmarks, history, downloads and Shields.
- **Onyx for iPhone and iPad**: ready to be built and submitted to the App Store ([steps](mobile/STORES.md)).
- **[Privacy policy](PRIVACY.md)** for all versions.

## 1.2.1

**Faster**
- **Restored tabs load when you click them.** Only the tab you were on and pinned tabs load at start. With 20 saved tabs, Onyx is ready about three times sooner and uses about 70% less memory.
- **Quicker start:** the first page no longer waits for the toolbar, and the block lists load earlier.

## 1.2.0

**New**
- **Command palette** (Ctrl+K): type the name of anything Onyx can do.
- **Find in all tabs** (Ctrl+Shift+F): searches the text of every open page and lists the tabs that have it.
- **Tab groups**: right-click a tab → Add to new group. Groups have a name and a colour, and collapse to one chip.
- **Sleeping tabs** (Settings → Startup, off by default): tabs unused for 30 minutes are unloaded and load again when you return. "Put to sleep" is also in the tab menu.
- **Container tabs**: a tab with its own throwaway session, and optionally its own proxy ("New container tab through a proxy…").
- **Per-site cookie blocking** in the Shields panel, next to scripts and fingerprinting.
- **My blocked sites** (Settings → Shields), and a "Block" button in the activity feed that adds to it.
- **Encrypted DNS** (Settings → Shields): Cloudflare, Quad9 or Mullvad.
- **Strong password suggestion** in sign-up forms; Onyx offers to save it afterwards.
- **Panic button** (Ctrl+Alt+Shift+X): clears cookies, cache and the saved session, then closes Onyx.
- **Picture-in-picture button** on videos, and **mouse gestures** (Windows, off by default).
- **Translate this page** (through Google Translate, only when you choose it).
- **Notes panel** in the sidebar, with "Add selection to notes" on right-click.
- **Named instances** with their own colour, and each instance keeps its own fingerprint between restarts.
- **Extensions' popup and options pages** open from the menu (Extensions…).
- **Crash page**: a crashed tab says so and offers a reload.
- **Auto-update on macOS** (needs a signed release, as on Windows and Linux).

## 1.1.9

**New**
- **Signed updates**: Onyx now installs an update by itself only if it carries the signature of Onyx's update key. An unsigned or altered installer is thrown away.
- **Auto-update for the Linux AppImage**: it downloads the new AppImage, checks its signature, and swaps the file when you close Onyx.
- **Protected video (DRM)** (Settings → Shields, off by default): turns on Widevine for services like Netflix. Onyx then lets Chromium fetch Google's Widevine module. Needs a restart.
- **Extensions** (Settings → Extensions): load unpacked extensions from folders. Extensions that change pages work; toolbar buttons and popups are not shown.
- **Tabs as a list**: a side panel with your tabs in a vertical list; click to switch, × to close.
- **Encrypted backup** (Settings → Privacy and data): bookmarks, settings, sidebar sites and shortcuts in one password-protected file, to restore on another computer.
- Every release is now started on real Windows and macOS machines and must load a page there.
- A weekly check opens an issue when a newer Chromium is out.

## 1.1.8

**New**
- **Search tabs** (Ctrl+Shift+A, or the menu): type to filter your open tabs, Enter to jump to one.
- **Reader view** (F9): shows just the article, as clean readable text. Press again to get the page back.
- **Screenshot of the whole page** (Ctrl+Shift+S): saved as a PNG in Downloads.
- **Check for leaked passwords** (Settings → Passwords): asks haveibeenpwned.com whether saved passwords are in known leaks. Only the first 5 characters of each password's SHA-1 hash are sent.
- **HTTPS only** (Settings → Shields, off by default): every site opens encrypted, with a warning when it can't.
- **Reject cookie banners** (on by default): Onyx presses "reject" on banners from the common consent tools and notes it in the activity feed.
- **Any page in the side panel**: "Show this page in the side panel" in the menu and "Open link in side panel" on links, for two pages side by side.
- **Activity feed**: a report card (grade, trackers, fingerprinting reads, tabs opened) and "Save this report".
- **Test proxies** (Settings → Instances): shows which proxies answer and how fast.

## 1.1.7

**New**
- **Activity feed.** A new sidebar button shows, live, what the site in your tab is trying to do: ads and trackers it tried to load, fingerprinting reads, permission requests, tabs it tried to open, background data sends. Each line is in plain words with the request or call behind it for developers. Kept in memory only.
- **Sites ask before opening tabs.** When a page tries to open another tab or window, Onyx asks first. Tick "Don't ask again for this site" to always allow or always block; the answer is listed under Settings → Privacy and data → Site permissions. Ctrl+click and middle click never ask.

- **AppImage for Linux.** Each release now also has `Onyx-<version>-x86_64.AppImage`: one file you make executable and run, no install.

**Fixed**
- Ctrl+click, middle click and Shift+click on a link open a new tab instead of loading in the same tab.

## 1.1.6

**New**
- **Site permission prompts.** A site asking for notifications, your location, the camera, the microphone or the clipboard now gets an Allow / Block question. Before, the request hung forever. Onyx remembers the answer per site (never from private tabs); Settings → Privacy and data lists them with a Forget button.
- **Export bookmarks.** The Bookmarks page saves the standard HTML file every browser can import.

**Fixed**
- **Windows updates no longer close a running Onyx.** The silent updater ended every Onyx process, including an instance still in use, and could cut off the last save. It now waits for Onyx to close and only the main Onyx updates.
- **A failed install keeps the old version.** Setup unpacks next to the old Onyx and swaps at the end, and can't be closed halfway.
- Canvas fingerprint protection: reading the canvas in small pieces no longer reveals the real pixels, and frames nested inside blank or `data:` frames are protected too.
- "Save password?" is offered only for a password you typed, and a page can't swap the login while the question is showing.
- Browser import copies files inside Onyx's own folder instead of the shared temp folder.
- "New instance" no longer crashes Onyx when it was started with an oddly encoded file name.
- Other open new-tab pages follow a changed GIF or video wallpaper.
- The Linux installer refuses to replace Onyx while it is running.

## 1.1.5

**New**
- **Video wallpapers.** The new tab page takes a WebM video (up to 200 MB) next to photos and GIFs. MP4 works only when Onyx can play its codec; H.264 isn't included.
- **More for instances.** An "Instance N" badge in the toolbar, "New instance" in the menu, and "Open link in new instance" on links and bookmarks.

**Privacy fixes**
- **No more background traffic to Google.** Chromium's clock check, component updates, "AI mode" check and preconnects to its built-in search engine are off. Idle, Onyx only checks GitHub for its own updates (plus Chromium's one-time spell-check dictionary download).
- Passwords saved in an instance could overwrite the main window's in the system keyring (macOS, Linux). Each instance now has its own entries; passwords saved inside an instance before this version need saving again.
- The fake-site warning could be skipped with a `user@` in the address.
- Fingerprint noise now depends on the picture or sound, so a page can't measure and remove it, and it also covers `data:` and `blob:` frames.
- "Forget me" and "Clear site data" also clear a site's subdomains (the ones in your history).
- Clearing history right before closing Onyx now sticks. A page can no longer flood your history by rewriting its own address.
- The Shields panel no longer loads a private tab's site icon in the normal profile. Links to local files or Onyx's own pages can't be opened from a page's right-click menu or by odd spellings on the command line.

**Fixed**
- A site in the side panel no longer keeps playing sound after the panel is closed.
- The window size is remembered when the last tab is closed; "Show in folder" finds files saved elsewhere than Downloads; tabs without an icon show the globe.
- Generic ad hiding works on sites that silence the console and on very large pages.
- Wallpaper picker: picking the same file again works, a full disk is reported, and toggling Reduced animations quickly can't leave the wrong image.
- Windows: Ctrl+Alt+Q now opens an instance when Onyx was started from a link.

## 1.1.4

- **Proxies with a login.** Settings → Instances takes `http://user:password@host:port`. The password goes into your system keyring (Windows DPAPI, macOS Keychain, the Linux keyring), never into Onyx's files, and the instance logs in to the proxy for every request, background ones included. Only `http://` proxies can take a login.
- **GIF wallpapers.** The new tab page takes a GIF (up to 50 MB) and keeps it moving. With Reduced animations it shows the first frame.

## 1.1.3

- **Instances.** Ctrl+Alt+Q (or Settings → Instances) opens another Onyx window with its own logins, cookies, history and passwords. List proxies in Settings → Instances (`socks5://127.0.0.1:9050` for Tor, or `http://host:port`) and each instance browses through its own proxy, so sites see a different IP address. WebRTC can't go around it. Without proxies an instance is separate but shares your IP address. Proxies that need a username and password aren't supported yet.
- **Smoother.** Onyx's own files (history, site icons, open tabs) are written to disk off the thread that handles input and scrolling. Canvas fingerprint protection does a sixteenth of the work on every read, and the ad hider looks at page changes in batches.

## 1.1.2

**Fixed**
- **The address bar takes more than one letter again, and Enter searches.** The suggestions dropdown opened in a window that grabbed the keyboard, so after the first letter nothing else reached the bar. Suggestions now have their own window that can never take the keyboard.
- **Clicking the address bar always selects the old address**, so what you type replaces it instead of being added to the end.

## 1.1.1

**New**
- **A Downloads button in the toolbar**, next to the menu. It opens your downloads in the side panel.

**Fixed**
- **Searching no longer pulls you back into the address bar.** Suggestions that arrived after you pressed Enter (or picked one, or clicked into the page) reopened the dropdown and took the keyboard away from the page.
- **Typing in the address bar is never wiped by a page update**, and clicking the bar always selects the old address instead of adding to it.
- **Esc keeps the suggestions closed** until you type again.
- **The Down arrow goes straight to the first suggestion.** The top row (what you typed) starts highlighted, and only the row Enter will open is blue.
- **Numbers, emails and abbreviations are searched**, not opened as websites: "3.5", "e.g.", "me@example.com".

## 1.1.0

**New**
- **Onyx for Linux.** A tarball for 64-bit Linux (Arch, Omarchy, Fedora, Debian, Ubuntu…) with a no-root `install.sh` that adds Onyx to your app launcher. Runs natively on Wayland (Hyprland, GNOME, KDE) and X11, with Chromium's sandbox on. Saved passwords go in your desktop keyring (Secret Service).
- **Make Onyx your default browser** from Settings → On startup, on Windows and Linux. Onyx never asks you about it on its own.
- **Links from other apps open in Onyx.** Opening a link while Onyx is running adds it as a tab in your window instead of starting a second copy.

**Fixed**
- **No more empty dark box on a Mac's first start.** The "Move in from another browser" dialog could appear before it had loaded and stay blank, with no way to close it. It now draws once it's ready, and Esc always closes a dialog.
- **Pages without a background of their own are white again** (plain text files and simple sites showed black text on Onyx's dark background since 1.0.9). Tabs still open dark, with no white flash.

## 1.0.9

**Fixed**
- **The address bar no longer kicks you out while typing.** A brief focus change when the suggestions dropdown appeared was cancelling your typing; the bar now holds your text and keeps editing through it, so you can type and search normally.
- **No more white flash** when opening, closing or switching tabs — every view now starts on a dark background.
- **Stronger YouTube ad blocking.** Ads that slip through are skipped or fast-forwarded, and YouTube's "ad blockers are not allowed" popup is dismissed and your video resumes.

**Changed**
- **Updates install themselves.** Instead of a popup asking you to download and run the installer, Onyx now downloads the update quietly in the background and applies it the next time you close and reopen — your data is kept. The new tab page's Update button is the only reminder.

## 1.0.8

**Fixed**
- **Typing in the address bar no longer gets cut off.** The search-suggestions dropdown was pulling keyboard focus away from the address bar the moment it appeared, so typing stopped. It no longer takes focus, so you can keep typing while the suggestions update.
- **No more white flash when switching or opening tabs.** New and switching tab views now paint on a dark background instead of flashing white before the page draws.

**Changed**
- **A flatter, sharper look.** Corners throughout are less rounded and the frosted-glass panels are now flatter, more solid surfaces — a cleaner, less glossy feel.

## 1.0.7

**New**
- **Search suggestions in the address bar.** As you type, a dropdown shows the search or site you're about to open, live suggestions from your search engine, and matching bookmarks and sites you've visited. Arrow keys move through them, Enter opens, Esc closes. The engine suggestions are fetched privately (no cookies, nothing cached); turn them off in Settings → Search engine to keep only your own bookmarks and history.
- **Migrating brings your saved passwords too.** Moving in from Chrome, Edge, Brave, Opera, Vivaldi or Chromium now also carries over its saved logins, not just bookmarks and history. They're decrypted on your computer with your own account (DPAPI on Windows, your Keychain on macOS) and re-encrypted by Onyx — nothing is sent anywhere, and the other browser isn't changed. Chrome's newest app-bound passwords stay locked to Chrome and can't be moved; the summary tells you how many. Cookies and live logins still can't come over.

## 1.0.6

**New**
- An **update popup**: when the daily check finds a newer Onyx, a dialog offers it (not only the new tab page's Update button). On Windows it downloads the installer, which updates in place and keeps your data.

**Fixed**
- **Clicks landed in the wrong place on Windows displays set above 100% scale** (125%, 150%). Onyx didn't declare high-DPI awareness, so Windows stretched the window and the tab close (×), new-tab (+) and other buttons missed where you clicked. Onyx is now per-monitor DPI aware.

## 1.0.5

- **Google migration takes the Takeout .zip directly.** Instead of unzipping first, pick the Takeout download itself and Onyx reads your bookmarks and history out of it, alongside the passwords CSV. (Cookies and live logins still can't come over — browsers encrypt those to themselves.)

## 1.0.4

- **Migrate from your Google account.** Settings → Migrate → From your Google account: choose the passwords file exported from Google Password Manager and Chrome's Bookmarks.html and BrowserHistory.json from Google Takeout, and Onyx adds your passwords (encrypted as it saves them), bookmarks and history.

## 1.0.3

- **Update check.** Once a day Onyx asks GitHub whether there's a newer version and, if so, shows an **Update** button on the new tab page (on Windows it downloads the new setup, which keeps your data). Settings → About shows whether you're up to date, with Check now and a switch to turn the check off. It sends nothing but the request itself.
- Onyx is now open source, under the GNU GPL v3.0 or later (it was source-available).
- The README says how Onyx was made: much of it was written by Claude, Anthropic's AI model, directed and tested by immanuelijn.

## 1.0.2

**New**
- When Onyx is already installed, setup offers two choices: **Update** (keeps your passwords, bookmarks, history and settings) or **Reinstall**, which erases them and installs a fresh copy after you confirm.
- **Fingerprinting protection**, on by default. Sites get slightly made-up values for what trackers measure to recognize your computer: canvas and WebGL drawings, audio processing, your graphics card's name and the number of processor cores. Each site sees different values, and they change every time Onyx starts, so sites can't link your visits; pages look and work the same. It also covers blank iframes, a common way around such protection. Turn it off for one site in the Shields panel, or for all in Settings → Shields.
- **A new Shields panel.** Click the shield for: the site with a big Shields switch, how many trackers and ads were blocked (click to see which), and under Advanced options **Block scripts** (turns JavaScript off for that site) and **Forget me when I close this site** (erases its cookies and data when its last tab closes). Plus **Clear site data** and a link to Shields settings.
- Bookmarks, shortcuts and suggestions show the sites' real icons, including bookmarks imported from another browser: Onyx fetches each site's own icon once instead of showing a letter. New tabs show Onyx's logo, and sites without an icon a globe.

**Fixed**
- Setup could, on a PC with a broken AppData setting, have deleted a folder named Onyx next to where it was started; it now refuses anything that isn't a full path in your user folder.
- Block scripts now covers both example.com and www.example.com.
- Browsers and Windows Defender could block the download as a virus. Setup ran hidden PowerShell commands to close Onyx and add shortcuts, and Onyx ran an encoded PowerShell script to show other browsers' icons in Import, which is how a lot of malware behaves. Setup now does this through Windows directly, and Import shows a letter for each browser on Windows instead of its icon.

## 1.0.1

**Fixed**
- Searching and clicking the toolbar's buttons did nothing on some PCs, and on Macs the window stayed black. Onyx recognized its own pages by the exact text of their address, which Chromium writes slightly differently (for example with a user name containing ' or brackets, or a lower-case drive letter), so Onyx refused its own toolbar. It now compares the actual folder. On Macs the folder was also written with a ".." in it.

## 1.0.0 · The Release

The first release of Onyx for everyday use.

**New**
- **Passwords.** After you sign in, Onyx asks to save the password. Click a login field later and your saved accounts drop down; pick one and Onyx fills the form. Passwords are encrypted by your system: DPAPI on Windows (only your Windows account on that computer can decrypt them), the Keychain on macOS. They are never sent anywhere and are only offered on the site they belong to. Manage them in Settings → Passwords: search, show, copy, delete, and sites set to "Never".
- **Reduced animations** in Settings → Appearance turns off Onyx's motion: sliding tabs, fading menus and dialogs, moving wallpapers.

**Fixed**
- Clicks on the **+** button and on the close button of the right-most tab were often ignored. The window's drag area was placed as if the toolbar started at the window's edge instead of after the sidebar, so it covered those buttons. Menus now also open exactly under their buttons.
- Security fixes from a full review before release, listed in SECURITY.md. The most important: links or files dropped onto Onyx's own views loaded there with full trust, and Onyx's command channel could be reached by a page that was just leaving. Also new: programs and scripts ask before downloading, pages can't flood you with downloads, and local web pages don't open in tabs.

## 0.7.0

- Migrate bookmarks and history from Chrome, Edge, Brave, Opera, Opera GX, Vivaldi, Chromium and Firefox.
- "Close all tabs?" dialog; tabs are restored on startup by default; Graphite is the default wallpaper.
- Shields are harder to detect: Onyx's own scriptlets run uBlock Origin's anti-adblock rules, and blocked ad scripts are replaced with harmless stand-ins. Requests made while the lists were still loading, or during a tab's first load, are now checked too.
- Onyx now quits when its last window closes.

## 0.6.1 and earlier

- 0.6: animated setup window, macOS support, new logo, promo film.
- 0.5: sidebar, side panel, bookmarks bar, site icons, sound indicator, Simple mode.
- 0.4: renamed from TP to Onyx; YouTube ad blocking, private tabs, history, settings.
- 0.2–0.3: Onyx's own Rust + CEF browser with Shields and an installer.
