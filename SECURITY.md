# Security

## Reporting a problem

Please don't open a public issue for a security problem. Use **Security → Report a vulnerability** on this repository's GitHub page. If that button isn't there, open an issue that only says you have a security report, without details, and the maintainer will contact you.

You'll get an answer within a week. Fixes ship in the next release, and the CHANGELOG credits you if you want.

## How Onyx protects you

- **Onyx's own pages are walled off from websites.** The toolbar, sidebar, menus, dialogs and settings are local pages with a private command channel (`window.onyxNative`). Only main frames showing a local file get that function, and the browser only obeys a command when the frame that sent it is one of Onyx's own pages, checked by that frame's own address. Onyx's views can't be navigated anywhere else, and nothing can be dropped onto them.
- **Saved passwords** are encrypted by the operating system: DPAPI on Windows (only your Windows account on that computer can decrypt them), the login Keychain on macOS. The passwords file holds sites and usernames only. A login is only offered on its own site (scheme, host and port), only fills the page's main frame, and only after you click or tab into a login field. Saving is never offered in private tabs.
- **Downloads** of programs, scripts, DLLs and web pages open the system's Save dialog first, so no page can drop one in your Downloads folder silently. A page that starts more than 5 downloads in 30 seconds is stopped.
- **Local web pages** (`.html`, `.svg` and similar files on your computer) don't open in Onyx: as `file://` pages they would share storage with Onyx's own pages. Pictures, videos, PDFs and text files still open.
- **Chromium's sandbox** is on in release builds. Onyx turns off no Chromium security feature.
- **No telemetry**, no accounts, no update pings. The only network requests are the ones the pages you visit make.

## Fixed in 1.0.0 (found in a review before release)

| Severity | Problem | Fix |
|---|---|---|
| High | A link or file dropped onto the toolbar, sidebar, menu or dialog loaded there, inside Onyx's trusted views, where it could send Onyx commands and read saved passwords. | Drops are refused, Onyx's views only load Onyx's pages, and commands are only obeyed from Onyx's own pages. |
| Medium | Onyx took commands from the console messages of any page whose *tab* showed an Onyx page, so a page that was just leaving (for example on Back or Home) could still send them. | Commands now travel through a private function, checked against the sending frame's own address. |
| Medium | A web page saved on your computer and opened in Onyx shared storage with Onyx's pages (bookmarks, settings). | Tabs don't open local web pages. |
| Medium | Pages could start downloads, of any file type and any number, without asking. | Save dialog for risky types; at most 5 downloads per page every 30 seconds. |
| Low | The saved-logins menu could be opened by a script moving focus, at a position the page chose, and took keyboard focus. | Only after a real click or Tab; position measured with functions the page can't replace and kept inside the page; focus stays in the field. |
| Low | Private tabs' site icons were loaded by the toolbar and cached on disk; pages could make the toolbar request any address. | Private tabs send no icon to the toolbar; only web and image addresses are loaded; the toolbar's requests go through Shields. |

## Known limits

- **Fingerprinting protection** runs in pages and their frames, not in web workers, and doesn't change fonts, screen size or time zone.

- **Showing a saved password doesn't ask for your computer password.** Anyone using your unlocked computer can open Settings → Passwords and click Show, as in most browsers without a primary password. Lock your computer when you step away.
- **Onyx isn't code-signed**, so Windows SmartScreen and macOS Gatekeeper warn on first run.
- **Mark of the Web:** it hasn't been checked yet whether Onyx's engine (CEF) adds Windows' "downloaded from the internet" mark to downloads. Without it, Windows may not warn when you open a downloaded program; the Save dialog for programs is Onyx's own warning.
- **Updates are manual:** download the new setup from this page. Chromium security fixes arrive with each Onyx release.
