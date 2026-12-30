//! The Onyx window: sidebar on the left; toolbar (tabs, address bar, bookmarks bar) on top; an
//! optional side panel and one page view per tab below; menus float above everything.
//! All functions run on the UI thread.

use crate::{app, client, google, menus, migrate, passwords, renderer, shields, store};
use cef::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Instant;

const TOOLBAR_BASE: i32 = 84;
const BOOKMARKS_BAR: i32 = 34;
/// Read by the panels' delegates whenever the window lays itself out.
pub static TOOLBAR_HEIGHT: AtomicI32 = AtomicI32::new(TOOLBAR_BASE + BOOKMARKS_BAR);
pub static SIDEBAR_WIDTH: AtomicI32 = AtomicI32::new(54);
pub static PANEL_WIDTH: AtomicI32 = AtomicI32::new(380);
const MAX_CLOSED: usize = 25;
/// Chromium's zoom steps, in percent.
const ZOOM_STEPS: [f64; 17] = [25., 33., 50., 67., 75., 80., 90., 100., 110., 125., 150., 175., 200., 250., 300., 400., 500.];

pub struct Tab {
    pub id: u32,
    pub view: BrowserView,
    pub title: String,
    pub url: String,
    pub favicon: String,
    pub loading: bool,
    pub pinned: bool,
    pub muted: bool,
    /// Restored from the last session and not opened yet: its page loads when the tab is first shown.
    pub waiting: bool,
    /// Frames of this tab that are playing sound now.
    pub audible: Vec<String>,
    /// Private tabs share an in-memory session that is thrown away when the last one closes.
    pub private: bool,
    /// A container tab's number (0: not one). Containers are private tabs with a session of their
    /// own, and maybe a proxy of their own; it is gone when the tab closes.
    pub container: u32,
    /// The tab group's name ("" for none). shortcut: groups aren't saved with the session, add them to Session when asked.
    pub group: String,
    /// When the user last had this tab in front (for putting unused tabs to sleep).
    pub last_active: Instant,
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Popup {
    /// Login popups (window.open with a size) stay real windows so the site can talk to them.
    Window,
    #[default]
    ForegroundTab,
    /// Middle click or Ctrl+click on a link.
    BackgroundTab,
}

pub struct Download {
    pub id: u32,
    pub name: String,
    pub path: String,
    pub url: String,
    pub received: i64,
    pub total: i64,
    pub done: bool,
    pub canceled: bool,
    pub time: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct Session {
    tabs: Vec<(String, bool)>, // (address as shown, pinned)
    active: usize,
}

#[derive(Default)]
pub struct State {
    pub window: Option<Window>,
    pub toolbar: Option<BrowserView>,
    toolbar_panel: Option<Panel>,
    pub content: Option<Panel>,
    pub tabs: Vec<Tab>,
    pub active: u32,
    next_id: u32,
    /// Set by on_before_popup for the next popup.
    pub popup: Popup,
    /// Sites the user chose to open despite a fake-site warning (this session only).
    pub allowed_hosts: Vec<String>,
    pub downloads: Vec<Download>,
    pub open_browsers: usize,
    pub closing: bool,
    /// Recently closed tabs, for Ctrl+Shift+T.
    closed: Vec<String>,
    started: bool,
    /// Links from the command line, opened after the startup tabs.
    pub launch_urls: Vec<String>,
    /// The permission question on screen: site, saved-answer key, from a private tab, how to answer.
    permission: Option<(String, String, bool, PermissionAnswer)>,
    /// The "open a new tab?" question on screen: site, address, from a private tab.
    popup_ask: Option<(String, String, bool)>,
    /// Containers opened so far (numbers them), tab groups shown collapsed, and "put unused tabs to sleep" (a preference).
    containers: u32,
    collapsed: Vec<String>,
    sleep_tabs: bool,
    /// The strong password Onyx last suggested: a script-filled login is only offered for saving if it has this password.
    generated: Option<String>,
    /// "Find in all tabs": the text looked for, and what each tab answered (tab, matches, text around the first).
    find_all: Option<(String, Vec<(u32, u64, String)>)>,
    /// Language for "Translate this page" (a preference; the system's language by default).
    translate_to: String,
    /// Keeps the screenshot's DevTools observer alive.
    shot: Option<Registration>,
    /// The open dialog's drawing code, replayed if dialog.html wasn't loaded yet when it was sent.
    dialog_code: String,
    search: String,
    startup: String,
    private_context: Option<RequestContext>,
    find_text: String,
    pub fullscreen: bool,
    saved_session: Option<(Vec<(String, bool)>, usize)>,
    sidebar: Option<BrowserView>,
    sidebar_panel: Option<Panel>,
    sidebar_on: bool,
    simple: bool,
    /// The side panel: Onyx's library or a site from the sidebar, next to the page.
    side_panel: Option<Panel>,
    panel_view: Option<BrowserView>,
    panel_target: String,
    menu: Option<OverlayController>,
    menu_view: Option<BrowserView>,
    /// Address-bar suggestions: their own overlay, one that can't take keyboard focus (the menu's
    /// can, and showing it took the keyboard from the address bar after one typed letter).
    suggest: Option<OverlayController>,
    suggest_view: Option<BrowserView>,
    suggest_open: bool,
    /// The open menu ("menu", "tabmenu 3"...), and the last one closed with when.
    menu_open: Option<String>,
    menu_closed: Option<(String, Instant)>,
    /// Onyx's dialogs (dialog.html): "Close all tabs?" and moving in from another browser.
    dialog: Option<OverlayController>,
    dialog_view: Option<BrowserView>,
    /// Ask before closing a window with several tabs (a preference), and the user's yes.
    confirm_close: bool,
    close_confirmed: bool,
    /// Window-dragging regions reported by the toolbar and sidebar pages, by browser id.
    drag: Vec<(i32, Vec<(Rect, i32)>)>,
    /// Offer to save passwords (a preference).
    save_passwords: bool,
    /// A login the page just sent, waiting for the page to move on before "Save password?".
    pending_login: Option<PendingLogin>,
    /// The tab and site the saved-logins menu was opened for.
    login_target: Option<(u32, String)>,
    /// Sites whose cookies and storage are erased when their last tab closes (a preference).
    forget: Vec<String>,
    /// Those of them open in a tab now.
    forget_open: Vec<String>,
}

pub struct PendingLogin {
    tab: u32,
    origin: String,
    username: String,
    password: String,
    update: bool,
    at: Instant,
}

impl State {
    pub fn search_engine(&self) -> String {
        self.search.clone()
    }

    pub fn sidebar_shown(&self) -> bool {
        self.sidebar_on
    }

    pub fn simple_mode(&self) -> bool {
        self.simple
    }
}

pub fn bookmarks_bar_shown() -> bool {
    TOOLBAR_HEIGHT.load(Ordering::Relaxed) > TOOLBAR_BASE
}

thread_local! {
    pub static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Borrow state briefly. Never call into CEF while borrowed: CEF may call back into Onyx.
pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

// ---------- URLs ----------

pub fn ui_url(page: &str) -> String {
    let path = app::ui_dir().join(page);
    let path = path.to_string_lossy().replace('\\', "/");
    let path = if path.starts_with('/') { path } else { format!("/{path}") };
    format!("file://{}", encode(&path, "/:"))
}

/// Is this one of Onyx's own pages? Compares the file path, not the URL text: Chromium escapes
/// some characters differently than encode() and writes the drive letter as C:, which made
/// a text match fail on some PCs (every toolbar click and search was then refused).
pub fn is_ui_url(url: &str) -> bool {
    ui_page(url).is_some()
}

/// The part of an Onyx page's URL after the ui folder ("settings.html#passwords"), or None.
fn ui_page(url: &str) -> Option<&str> {
    let dir = app::ui_dir().to_string_lossy().replace('\\', "/");
    page_in_dir(url, &dir)
}

fn page_in_dir<'a>(url: &'a str, dir: &str) -> Option<&'a str> {
    let rest = url.strip_prefix("file://")?;
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let path = String::from_utf8_lossy(&percent_decode(&rest[..end])).into_owned();
    if path.split(['/', '\\']).any(|part| part == "..") {
        return None;
    }
    let dir = format!("/{}/", dir.trim_start_matches('/').trim_end_matches('/'));
    // Windows and macOS folders ignore letter case (and Chromium upper-cases the drive letter).
    let inside = if cfg!(target_os = "linux") {
        path.starts_with(&dir)
    } else {
        path.len() >= dir.len() && path.is_char_boundary(dir.len()) && path[..dir.len()].eq_ignore_ascii_case(&dir)
    };
    // The page is the file name: Onyx's pages all sit directly in the ui folder.
    inside.then(|| &rest[rest[..end].rfind('/').map_or(0, |i| i + 1)..])
}

fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

pub fn new_tab_url(private: bool) -> String {
    ui_url("newtab.html") + if private { "?private" } else { "" }
}

/// Onyx's pages as the address bar shows them: onyx://settings, onyx://history... The new tab page shows nothing.
pub fn display_url(url: &str) -> String {
    let Some(page) = ui_page(url) else { return url.to_string() };
    let (file, hash) = page.split_once('#').unwrap_or((page, ""));
    match file.split('?').next().unwrap_or_default() {
        "library.html" if !hash.is_empty() => format!("onyx://{hash}"),
        "settings.html" => "onyx://settings".into(),
        // A crashed or sleeping tab still shows the address of the page it stands in for.
        "stopped.html" => String::from_utf8_lossy(&percent_decode(hash.split('&').next().unwrap_or_default())).into_owned(),
        _ => String::new(),
    }
}

/// Percent-encodes everything except letters, digits, `-._~` and `keep`.
pub fn encode(text: &str, keep: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) || keep.as_bytes().contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// Search engines Onyx offers. None of them is Google.
pub fn search_url(engine: &str, query: &str) -> String {
    let q = encode(query, "");
    match engine {
        "brave" => format!("https://search.brave.com/search?q={q}"),
        "startpage" => format!("https://www.startpage.com/do/search?q={q}"),
        "mojeek" => format!("https://www.mojeek.com/search?q={q}"),
        "ecosia" => format!("https://www.ecosia.org/search?q={q}"),
        // kae=d: DuckDuckGo's dark theme, to match Onyx.
        _ => format!("https://duckduckgo.com/?q={q}&kae=d"),
    }
}

pub fn search_name(engine: &str) -> &'static str {
    match engine {
        "brave" => "Brave Search",
        "startpage" => "Startpage",
        "mojeek" => "Mojeek",
        "ecosia" => "Ecosia",
        _ => "DuckDuckGo",
    }
}

/// The selected engine's own "search suggestions" endpoint, or None when it has none. Each query
/// only ever goes to the engine the user already searches with, never a third party.
fn suggest_url(engine: &str, query: &str) -> Option<String> {
    let q = encode(query, "");
    match engine {
        "brave" => Some(format!("https://search.brave.com/api/suggest?q={q}")),
        "ecosia" => Some(format!("https://ac.ecosia.org/autocomplete?q={q}&type=list")),
        "startpage" | "mojeek" => None, // no public suggest endpoint; local suggestions only
        _ => Some(format!("https://duckduckgo.com/ac/?q={q}&type=list")), // DuckDuckGo
    }
}

/// Parses an OpenSearch-style suggestions reply: ["query",["s1","s2",...]], or [{"phrase":".."}],
/// or {"suggestions":[{"term":".."}]}. Tolerant: anything unexpected yields nothing.
fn parse_suggestions(bytes: &[u8]) -> Vec<String> {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else { return vec![] };
    let strings = |arr: &[Value]| arr.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect::<Vec<_>>();
    if let Some(arr) = value.as_array() {
        if let Some(list) = arr.get(1).and_then(Value::as_array) {
            return strings(list); // ["query", ["s1", ...]]
        }
        return arr.iter().filter_map(|o| o.get("phrase").and_then(Value::as_str).map(str::to_owned)).collect();
    }
    value.get("suggestions").and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|o| o.get("term").and_then(Value::as_str).map(str::to_owned)).collect())
        .unwrap_or_default()
}

wrap_urlrequest_client! {
    struct SuggestClient {
        query: String,
        body: std::rc::Rc<std::cell::RefCell<Vec<u8>>>,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, len: usize) {
            let mut body = self.body.borrow_mut();
            if !data.is_null() && len > 0 && body.len() + len <= 64 * 1024 {
                body.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len) });
            }
        }
        fn on_request_complete(&self, _request: Option<&mut Urlrequest>) {
            let suggestions = parse_suggestions(&self.body.borrow());
            let list: Vec<&String> = suggestions.iter().take(8).collect();
            // The toolbar drops these if the user has typed on since (JS compares `query`).
            toolbar_js(&format!("onyx.suggestions({}, {})", json!(list), json!(self.query)));
        }
    }
}

/// Fetches live search suggestions for `query` from the current engine and hands them to the
/// toolbar. No cookies are sent (UR_FLAG_ALLOW_STORED_CREDENTIALS is left off).
fn fetch_suggestions(query: &str) {
    let query = query.trim();
    if query.is_empty() || query.len() > 200 {
        return;
    }
    let Some(url) = suggest_url(&engine(), query) else { return };
    let Some(request) = request_create() else { return };
    request.set_url(Some(&CefString::from(url.as_str())));
    request.set_method(Some(&CefString::from("GET")));
    request.set_flags(1 | 4); // UR_FLAG_SKIP_CACHE | UR_FLAG_DISABLE_CACHE, no stored credentials
    let mut client = SuggestClient::new(query.to_string(), std::rc::Rc::new(std::cell::RefCell::new(Vec::new())));
    // Hold the handle until it completes: dropping our only reference can cancel the request. A new
    // keystroke replaces (and so cancels) the previous in-flight one, which is what we want anyway.
    let handle = urlrequest_create(Some(&mut request.clone()), Some(&mut client), None);
    SUGGEST_REQUEST.with(|r| *r.borrow_mut() = handle);
}

thread_local! {
    static SUGGEST_REQUEST: RefCell<Option<Urlrequest>> = const { RefCell::new(None) };
    static UPDATE_REQUEST: RefCell<Option<Urlrequest>> = const { RefCell::new(None) };
}

// ---------- Silent auto-update: download the installer in the background, apply it on exit ----------

/// Where a downloaded update installer waits until Onyx next closes.
fn update_dir() -> std::path::PathBuf {
    app::profile_dir().with_file_name("updates")
}

/// True if `latest` is a higher version than `current` (both "x.y.z").
fn newer_version(latest: &str, current: &str) -> bool {
    let part = |s: &str, i| s.split('.').nth(i).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
    for i in 0..3 {
        if part(latest, i) != part(current, i) {
            return part(latest, i) > part(current, i);
        }
    }
    false
}

/// Onyx's update key (Ed25519, public half). The private half is a secret of the release workflow,
/// which signs each Windows installer; Onyx runs a downloaded update only if the signature fits.
const UPDATE_KEY: [u8; 32] = [
    40, 243, 108, 50, 245, 148, 154, 51, 153, 199, 185, 66, 73, 99, 168, 123, 154, 8, 251, 66, 250, 229, 89, 175, 172, 96, 60, 32, 149,
    217, 205, 225,
];

/// Is `signature` (base64) the update key's signature of `message`?
fn signed_by_update_key(message: &[u8], signature: &str) -> bool {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    use ed25519_dalek::{Signature, VerifyingKey};
    let Ok(bytes) = BASE64_STANDARD.decode(signature.trim()) else { return false };
    let (Ok(signature), Ok(key)) = (Signature::from_slice(&bytes), VerifyingKey::from_bytes(&UPDATE_KEY)) else { return false };
    key.verify_strict(message, &signature).is_ok()
}

/// The release workflow signs the installer's SHA-256, written as 64 lowercase hex characters.
fn update_is_signed(file: &std::path::Path, signature: &str) -> bool {
    use sha2::{Digest, Sha256};
    let Ok(mut file) = std::fs::File::open(file) else { return false };
    let mut hasher = Sha256::new();
    if std::io::copy(&mut file, &mut hasher).is_err() {
        return false;
    }
    let digest: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    signed_by_update_key(digest.as_bytes(), signature)
}

wrap_urlrequest_client! {
    struct SignatureClient {
        version: String,
        body: std::rc::Rc<RefCell<Vec<u8>>>,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, len: usize) {
            let mut body = self.body.borrow_mut();
            if !data.is_null() && len > 0 && body.len() + len <= 4096 {
                body.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len) });
            }
        }
        /// The signature is here: the downloaded installer becomes "ready" only if it fits.
        fn on_request_complete(&self, _request: Option<&mut Urlrequest>) {
            let dir = update_dir();
            let (part, installer) = (dir.join("installer.part"), dir.join("Onyx-Setup.exe"));
            let signature = String::from_utf8_lossy(&self.body.borrow()).to_string();
            if update_is_signed(&part, &signature) && std::fs::rename(&part, &installer).is_ok() {
                let _ = std::fs::write(dir.join("ready"), &self.version);
            } else {
                let _ = std::fs::remove_file(&part); // unsigned or tampered with: never run
            }
            UPDATE_REQUEST.with(|r| *r.borrow_mut() = None);
        }
    }
}

wrap_urlrequest_client! {
    struct UpdateClient {
        version: String,
        expected: u64,
        url: String,
        file: std::rc::Rc<RefCell<Option<std::fs::File>>>,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, len: usize) {
            use std::io::Write;
            if !data.is_null() && len > 0 {
                if let Some(file) = self.file.borrow_mut().as_mut() {
                    let _ = file.write_all(unsafe { std::slice::from_raw_parts(data, len) });
                }
            }
        }
        fn on_request_complete(&self, _request: Option<&mut Urlrequest>) {
            self.file.borrow_mut().take(); // close the file before checking/renaming it
            finish_update_download(&self.version, self.expected, &self.url);
        }
    }
}

/// Downloads the installer for `version` (expected exactly `size` bytes) from `url` into update_dir,
/// so it can be applied silently when Onyx next closes. No cookies are sent. A download that doesn't
/// end at exactly `size` bytes is discarded, so a truncated file is never run.
fn download_update(version: &str, size: u64, url: &str) {
    // Instances leave updating to the main Onyx (one download, one installer run).
    if version.is_empty() || !url.starts_with("https://github.com/immanuelijn/onyx-browser/") || url.contains("..") || size < 10_000_000 || app::instance().is_some() {
        return;
    }
    // The Windows installer, the Mac setup zip and a Linux AppImage (which replaces its own file) update themselves.
    if cfg!(all(unix, not(target_os = "macos"))) && std::env::var_os("APPIMAGE").is_none() {
        return;
    }
    let dir = update_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    // Already staged this version? Don't download it again.
    if std::fs::read_to_string(dir.join("ready")).is_ok_and(|v| v.trim() == version) {
        return;
    }
    let Ok(file) = std::fs::File::create(dir.join("installer.part")) else { return };
    let Some(request) = request_create() else { return };
    request.set_url(Some(&CefString::from(url)));
    request.set_method(Some(&CefString::from("GET")));
    request.set_flags(1 | 4); // skip + disable cache, no stored credentials
    let mut client = UpdateClient::new(version.to_string(), size, url.to_string(), std::rc::Rc::new(RefCell::new(Some(file))));
    let handle = urlrequest_create(Some(&mut request.clone()), Some(&mut client), None);
    UPDATE_REQUEST.with(|r| *r.borrow_mut() = handle);
}

/// The installer is down. With the right size, fetch its signature ("<installer>.sig" in the same
/// release), which decides whether it is kept (SignatureClient); a wrong size is discarded now.
fn finish_update_download(version: &str, expected: u64, url: &str) {
    let part = update_dir().join("installer.part");
    let request = std::fs::metadata(&part).is_ok_and(|m| m.len() == expected).then(request_create).flatten();
    let Some(request) = request else {
        let _ = std::fs::remove_file(&part); // truncated or wrong size: try again on the next check
        UPDATE_REQUEST.with(|r| *r.borrow_mut() = None);
        return;
    };
    request.set_url(Some(&CefString::from(format!("{url}.sig").as_str())));
    request.set_method(Some(&CefString::from("GET")));
    request.set_flags(1 | 4);
    let mut client = SignatureClient::new(version.to_string(), std::rc::Rc::new(RefCell::new(Vec::new())));
    let handle = urlrequest_create(Some(&mut request.clone()), Some(&mut client), None);
    UPDATE_REQUEST.with(|r| *r.borrow_mut() = handle);
}

/// On exit: if a newer update was downloaded, run its installer silently (it waits up to a minute for
/// every Onyx to close, never closes one itself, replaces Onyx in place keeping data, and doesn't
/// relaunch — the user reopens). Applied once.
pub fn apply_update_on_exit() {
    if app::instance().is_some() {
        return;
    }
    let dir = update_dir();
    let Ok(version) = std::fs::read_to_string(dir.join("ready")) else { return };
    let installer = dir.join("Onyx-Setup.exe");
    if newer_version(version.trim(), env!("CARGO_PKG_VERSION")) && installer.exists() {
        let _ = std::fs::remove_file(dir.join("ready")); // apply at most once
        #[cfg(windows)]
        let _ = std::process::Command::new(&installer).arg("--silent").spawn();
        // macOS: the download is the setup zip. Unpack it and let "Onyx Setup" install without a window, as on Windows.
        #[cfg(target_os = "macos")]
        {
            let unpacked = dir.join("setup");
            let _ = std::fs::remove_dir_all(&unpacked);
            let ok = std::process::Command::new("/usr/bin/ditto").arg("-x").arg("-k").arg(&installer).arg(&unpacked).status().is_ok_and(|s| s.success());
            let setup = unpacked.join("Onyx Setup.app/Contents/MacOS/Onyx Setup");
            if ok && setup.is_file() {
                let _ = std::process::Command::new(setup).arg("--silent").spawn();
            }
            let _ = std::fs::remove_file(&installer);
        }
        // An AppImage: put the new file beside the running one, then swap (the running one stays open).
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Some(appimage) = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from) {
            use std::os::unix::fs::PermissionsExt;
            let new = appimage.with_extension("new");
            let swapped = std::fs::copy(&installer, &new).is_ok()
                && std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).is_ok()
                && std::fs::rename(&new, &appimage).is_ok();
            if !swapped {
                let _ = std::fs::remove_file(&new);
            }
            let _ = std::fs::remove_file(&installer);
        }
    }
}

/// Turns address-bar input into a URL: an Onyx page, a web address, or a search.
pub fn to_url(input: &str, engine: &str) -> String {
    let text = input.trim();
    if let Some(page) = text.strip_prefix("onyx://") {
        let page = page.trim_end_matches('/');
        return match page {
            "history" | "bookmarks" | "downloads" => format!("{}#{page}", ui_url("library.html")),
            "settings" => ui_url("settings.html"),
            "passwords" => format!("{}#passwords", ui_url("settings.html")),
            _ => new_tab_url(false),
        };
    }
    let has_scheme = ["http://", "https://", "file://", "about:", "view-source:"]
        .iter()
        .any(|s| text.to_ascii_lowercase().starts_with(s));
    if has_scheme {
        return text.to_string();
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or_default();
    let (host_name, port) = host.split_once(':').unwrap_or((host, "0"));
    let local = host_name == "localhost" || host_name.parse::<std::net::Ipv4Addr>().is_ok();
    if !text.contains(char::is_whitespace) && port.parse::<u16>().is_ok() && (local || is_domain(host_name)) {
        return format!("{}://{text}", if local { "http" } else { "https" });
    }
    search_url(engine, text)
}

/// "example.com", "sub.example.co.uk": labels of letters, digits and hyphens, ending in a
/// top-level domain of letters. So "3.5", "e.g.", "a@b.com" and "what...why" are searches.
fn is_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-'))
        && labels.last().is_some_and(|tld| tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic))
}

fn engine() -> String {
    with(|s| s.search.clone())
}

// ---------- Window ----------

/// A view showing one of Onyx's own window parts (toolbar, sidebar, menu).
fn chrome_view(page: &str, background: u32, menu: bool) -> Option<BrowserView> {
    let mut chrome_client = client::OnyxClient::new(client::Kind::Toolbar);
    let settings = BrowserSettings { background_color: background, ..Default::default() };
    browser_view_create(
        Some(&mut chrome_client),
        Some(&CefString::from(ui_url(page).as_str())),
        Some(&settings),
        None,
        None,
        Some(&mut client::OnyxBrowserViewDelegate::new(false, menu)),
    )
}

pub fn open_window() {
    let (toolbar, sidebar, menu) =
        (chrome_view("toolbar.html", 0xFF000000, false), chrome_view("sidebar.html", 0xFF050506, false), chrome_view("menu.html", 0xFF1E1E22, true));
    let dialog = chrome_view("dialog.html", 0xFF1E1E22, false);
    let suggest = chrome_view("menu.html", 0xFF1E1E22, false);
    with(|s| {
        s.suggest_view = suggest;
        s.dialog_view = dialog;
        s.toolbar = toolbar;
        s.sidebar = sidebar;
        s.menu_view = menu;
        s.sidebar_on = true;
    });
    window_create_top_level(Some(&mut client::MainWindowDelegate::new()));
}

/// Called once the main window exists: lay out toolbar + tab area. Tabs open once the toolbar
/// has sent the user's preferences (see "ready").
pub fn build_window(window: &Window) {
    window.set_title(Some(&CefString::from(crate::app::window_title().as_str())));
    if let (Ok(png), Some(mut icon)) = (std::fs::read(app::ui_dir().join("icon.png")), image_create()) {
        icon.add_png(1.0, Some(&png));
        window.set_window_app_icon(Some(&mut icon));
        window.set_window_icon(Some(&mut icon));
    }
    let row = |horizontal: i32| BoxLayoutSettings { horizontal, cross_axis_alignment: AxisAlignment::STRETCH, ..Default::default() };
    // [sidebar | [toolbar / [side panel | tabs]]]
    let layout = window.set_to_box_layout(Some(&row(1)));
    let sidebar_panel = panel_create(Some(&mut client::SizedPanel::new(&SIDEBAR_WIDTH, true)));
    let main = panel_create(None);
    let toolbar_panel = panel_create(Some(&mut client::SizedPanel::new(&TOOLBAR_HEIGHT, false)));
    let body = panel_create(None);
    let side_panel = panel_create(Some(&mut client::SizedPanel::new(&PANEL_WIDTH, true)));
    let content = panel_create(None);
    let (Some(layout), Some(sidebar_panel), Some(main), Some(toolbar_panel), Some(body), Some(side_panel), Some(content)) =
        (layout, sidebar_panel, main, toolbar_panel, body, side_panel, content)
    else {
        return;
    };
    let (toolbar, sidebar, menu_view, dialog_view) = with(|s| (s.toolbar.clone(), s.sidebar.clone(), s.menu_view.clone(), s.dialog_view.clone()));
    let suggest_view = with(|s| s.suggest_view.clone());
    let fill = |panel: &Panel, view: Option<&BrowserView>| {
        panel.set_to_fill_layout();
        if let Some(view) = view {
            panel.add_child_view(Some(&mut View::from(view)));
        }
    };
    fill(&sidebar_panel, sidebar.as_ref());
    fill(&toolbar_panel, toolbar.as_ref());
    fill(&side_panel, None);
    fill(&content, None);
    // Dark, so the brief gap while switching tabs (old view hidden before the new one shows) and the
    // moment before a page first paints show dark rather than a white flash.
    View::from(&content).set_background_color(0xFF0B0B0D);
    side_panel.set_visible(0);
    if let Some(body_layout) = body.set_to_box_layout(Some(&row(1))) {
        body.add_child_view(Some(&mut View::from(&side_panel)));
        body.add_child_view(Some(&mut View::from(&content)));
        body_layout.set_flex_for_view(Some(&mut View::from(&content)), 1);
    }
    if let Some(main_layout) = main.set_to_box_layout(Some(&row(0))) {
        main.add_child_view(Some(&mut View::from(&toolbar_panel)));
        main.add_child_view(Some(&mut View::from(&body)));
        main_layout.set_flex_for_view(Some(&mut View::from(&body)), 1);
    }
    window.add_child_view(Some(&mut View::from(&sidebar_panel)));
    window.add_child_view(Some(&mut View::from(&main)));
    layout.set_flex_for_view(Some(&mut View::from(&main)), 1);

    // Menus: one view floating above the window, shown where a menu opens.
    let menu = menu_view.and_then(|v| window.add_overlay_view(Some(&mut View::from(&v)), DockingMode::CUSTOM, 1));
    if let Some(menu) = &menu {
        menu.set_visible(0);
    }
    // can_activate = 0: shown without ever taking the keyboard from the address bar.
    let suggest = suggest_view.and_then(|v| window.add_overlay_view(Some(&mut View::from(&v)), DockingMode::CUSTOM, 0));
    if let Some(suggest) = &suggest {
        suggest.set_visible(0);
    }
    let dialog = dialog_view.and_then(|v| window.add_overlay_view(Some(&mut View::from(&v)), DockingMode::CUSTOM, 1));
    if let Some(dialog) = &dialog {
        dialog.set_visible(0);
    }

    with(|s| {
        s.window = Some(window.clone());
        s.content = Some(content);
        s.toolbar_panel = Some(toolbar_panel);
        s.sidebar_panel = Some(sidebar_panel);
        s.side_panel = Some(side_panel);
        s.menu = menu;
        s.suggest = suggest;
        s.dialog = dialog;
    });
    window.show();
    open_with_saved_prefs();
}

/// Shows or hides the sidebar and side panel and resizes the toolbar, after a setting changed.
fn relayout() {
    let (window, toolbar_panel, sidebar_panel, side_panel, sidebar_on, panel_on, fullscreen) = with(|s| {
        (s.window.clone(), s.toolbar_panel.clone(), s.sidebar_panel.clone(), s.side_panel.clone(), s.sidebar_on, !s.panel_target.is_empty(), s.fullscreen)
    });
    if let Some(p) = toolbar_panel {
        p.set_visible((!fullscreen) as i32);
        p.invalidate_layout();
    }
    if let Some(p) = sidebar_panel {
        p.set_visible((sidebar_on && !fullscreen) as i32);
    }
    if let Some(p) = side_panel {
        p.set_visible((panel_on && !fullscreen) as i32);
    }
    if let Some(window) = window {
        window.layout();
    }
    refresh_drag_regions();
}

/// The toolbar and sidebar say which of their parts move the window (CSS app-region: drag),
/// in their own coordinates. The window wants all of them in its coordinates.
pub fn set_drag_regions(browser: &Browser, regions: &[DraggableRegion]) {
    let id = browser.identifier();
    let list = regions.iter().map(|r| (r.bounds.clone(), r.draggable)).collect();
    with(|s| {
        s.drag.retain(|(b, _)| *b != id);
        s.drag.push((id, list));
    });
    refresh_drag_regions();
}

fn refresh_drag_regions() {
    let (window, views, drag) = with(|s| (s.window.clone(), [s.toolbar.clone(), s.sidebar.clone()], s.drag.clone()));
    let Some(window) = window else { return };
    let mut all = Vec::new();
    for view in views.into_iter().flatten().filter(|v| v.is_drawn() != 0) {
        let Some(id) = view.browser().map(|b| b.identifier()) else { continue };
        let origin = origin_in_window(&View::from(&view));
        for (_, regions) in drag.iter().filter(|(b, _)| *b == id) {
            all.extend(regions.iter().map(|(r, draggable)| DraggableRegion {
                bounds: Rect { x: r.x + origin.x, y: r.y + origin.y, width: r.width, height: r.height },
                draggable: *draggable,
            }));
        }
    }
    window.set_draggable_regions(Some(&all));
}

/// Converts a point in the view showing `browser` (toolbar, sidebar, a tab, the side panel) to window coordinates.
pub fn point_in_window(browser: &Browser, x: i32, y: i32) -> Option<Point> {
    let id = browser.identifier();
    let view = with(|s| {
        [s.toolbar.clone(), s.sidebar.clone(), s.panel_view.clone()]
            .into_iter()
            .flatten()
            .chain(s.tabs.iter().map(|t| t.view.clone()))
            .find(|v| v.browser().is_some_and(|b| b.identifier() == id))
    })?;
    let origin = origin_in_window(&View::from(&view));
    Some(Point { x: origin.x + x, y: origin.y + y })
}

/// Where `view` sits in the window, from its parents' positions. CEF's convert_point_to_window
/// answered (0, 0) for the toolbar, which sits right of the sidebar: the drag regions then
/// covered the + button and tab close buttons, and clicks on them were lost.
fn origin_in_window(view: &View) -> Point {
    let mut origin = Point { x: 0, y: 0 };
    let mut current = view.clone();
    while let Some(parent) = current.parent_view() {
        let bounds = current.bounds();
        origin.x += bounds.x;
        origin.y += bounds.y;
        current = parent;
    }
    origin
}

// ---------- Passwords (login.js reports, passwords.rs keeps them) ----------

/// A report from login.js in `frame_url` of `browser`'s tab.
pub fn login_report(browser: &Browser, frame_url: &str, main_frame: bool, args: &[String]) {
    let (Some(tab), Some(origin)) = (tab_id(browser), passwords::origin_of(frame_url)) else { return };
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    match arg(0).as_str() {
        // A mouse gesture in the tab in front (page.js; only sent with the preference on).
        "gesture" if shields::GESTURES.load(Ordering::Relaxed) && with(|s| s.active == tab) => match arg(1).as_str() {
            "back" => browser.go_back(),
            "forward" => browser.go_forward(),
            "close" => close_tab(tab),
            "new" => new_tab(&new_tab_url(false)),
            _ => {}
        },
        kind @ ("submit" | "scripted") => {
            let (username, password) = (arg(1), arg(2));
            if kind == "scripted" && with(|s| s.generated.as_deref() != Some(password.as_str())) {
                return;
            }
            let private = with(|s| s.tabs.iter().any(|t| t.id == tab && t.private));
            if password.is_empty() || private || !with(|s| s.save_passwords) || passwords::never(&origin) {
                return;
            }
            // Not while "Save password?" is showing: the login it names must be the one that gets saved.
            if with(|s| s.dialog_code.starts_with("onyxDialog.savePassword")) {
                return;
            }
            let update = match passwords::check(&origin, &username, &password) {
                passwords::Saved::Same => return,
                passwords::Saved::Changed => true,
                passwords::Saved::New => false,
            };
            with(|s| s.pending_login = Some(PendingLogin { tab, origin, username, password, update, at: Instant::now() }));
        }
        "done" => offer_save_password(tab),
        "close" => {
            if with(|s| s.menu_open.as_deref() == Some("logins")) {
                hide_menu();
            }
        }
        "focus" if main_frame => {
            let logins = passwords::logins_for(&origin);
            let num = |i: usize| arg(i).parse::<i32>().unwrap_or(0);
            // An empty "choose a password" field: offer a strong one (not in private tabs, which save nothing).
            let suggest = arg(4) == "new" && with(|s| s.save_passwords && !s.tabs.iter().any(|t| t.id == tab && t.private));
            if (logins.is_empty() && !suggest) || with(|s| s.active != tab) {
                return;
            }
            // Keep the menu inside the page whatever position the page reports.
            let Some(view) = with(|s| s.tabs.iter().find(|t| t.id == tab).map(|t| t.view.clone())) else { return };
            let size = view.bounds();
            let (x, y) = (num(1).clamp(0, size.width.max(0)), (num(2) + 4).clamp(0, size.height.max(0)));
            let Some(point) = point_in_window(browser, x, y) else { return };
            with(|s| s.login_target = Some((tab, origin)));
            menus::show_logins(point, &logins.iter().map(|l| (l.id, l.username.clone())).collect::<Vec<_>>(), suggest);
        }
        _ => {}
    }
}

/// A tab finished loading: if it just sent a login, this is the moment to offer saving it.
pub fn login_page_loaded(browser: &Browser) {
    if let Some(tab) = tab_id(browser) {
        offer_save_password(tab);
    }
}

fn offer_save_password(tab: u32) {
    let (fresh, active) = with(|s| {
        s.pending_login = s.pending_login.take().filter(|p| p.at.elapsed().as_secs() < 120);
        (s.pending_login.as_ref().filter(|p| p.tab == tab).map(|p| (p.origin.clone(), p.username.clone(), p.update)), s.active == tab)
    });
    let Some((origin, username, update)) = fresh.filter(|_| active) else { return };
    let site = origin.split_once("://").map_or(origin.as_str(), |(_, h)| h).to_string();
    let card = json!({ "site": site, "username": username, "update": update });
    show_dialog(420, 232, &format!("onyxDialog.savePassword({card})"));
}

/// 20 characters from the system's random source: letters and digits without look-alikes, and symbols most sites accept.
fn strong_password() -> Option<String> {
    const CHARS: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!@#$%*-_+=";
    let mut bytes = [0u8; 40];
    getrandom::getrandom(&mut bytes).ok()?;
    // Two random bytes per character keep every character (almost exactly) equally likely.
    Some(bytes.chunks(2).map(|b| CHARS[(u16::from_le_bytes([b[0], b[1]]) as usize) % CHARS.len()] as char).collect())
}

/// Fills the page's empty password fields (password and "repeat password") with `password`.
const GENERATE_JS: &str = "(password) => {
  const active = document.activeElement;
  const root = (active && (active.form || (active.closest && active.closest('form')))) || document;
  for (const field of root.querySelectorAll('input[type=password]')) {
    if (field.value || !field.getClientRects().length) continue;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    set.call(field, password);
    field.dispatchEvent(new Event('input', { bubbles: true }));
    field.dispatchEvent(new Event('change', { bubbles: true }));
  }
}";

/// "Use a strong password", picked from the menu under a sign-up form's password field.
fn fill_strong_password() {
    let Some((tab, origin)) = with(|s| s.login_target.take()) else { return };
    let Some(frame) = tab_browser(tab).and_then(|b| b.main_frame()) else { return };
    if passwords::origin_of(&client::owned(frame.url())).as_deref() != Some(origin.as_str()) {
        return;
    }
    let Some(password) = strong_password() else {
        toast("Onyx couldn't make a password: the system gave no random numbers");
        return;
    };
    let code = format!("({GENERATE_JS})({})", json!(password));
    frame.execute_java_script(Some(&CefString::from(code.as_str())), Some(&CefString::from("")), 0);
    with(|s| s.generated = Some(password));
    toast("Strong password filled in. Onyx offers to save it once you finish signing up");
}

/// The user picked a saved login from the menu under a login field.
fn fill_login(id: u64) {
    let Some((tab, origin)) = with(|s| s.login_target.take()) else { return };
    // The login must belong to the site, and the tab must still show that site.
    let Some(login) = passwords::logins_for(&origin).into_iter().find(|l| l.id == id) else { return };
    let Some(frame) = tab_browser(tab).and_then(|b| b.main_frame()) else { return };
    if passwords::origin_of(&client::owned(frame.url())).as_deref() != Some(origin.as_str()) {
        return;
    }
    let Some(password) = passwords::password(id) else {
        toast("Onyx couldn't unlock this password.");
        return;
    };
    passwords::mark_used(id);
    let code = format!("({})({}, {})", FILL_JS, json!(login.username), json!(password));
    frame.execute_java_script(Some(&CefString::from(code.as_str())), Some(&CefString::from("")), 0);
}

/// Puts a username and password into the focused login form, the way typing would.
const FILL_JS: &str = r#"(user, password) => {
  const shown = (el) => el.isConnected && el.getClientRects().length > 0;
  const focused = document.activeElement;
  const root = (focused && (focused.form || focused.closest('form'))) || document;
  const fields = [...root.querySelectorAll('input')].filter(shown);
  const pw = fields.find((i) => i.type === 'password');
  const before = pw ? fields.slice(0, fields.indexOf(pw)) : fields;
  const name = before.filter((i) => /^(text|email|tel|)$/.test(i.type)).pop();
  const set = (el, value) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  };
  if (name && user) set(name, user);
  if (pw) set(pw, password);
}"#;

fn password_command(name: &str, arg: &str, source: Option<&Browser>) {
    match name {
        "pw-save" | "pw-never" | "pw-dismiss" => {
            hide_dialog();
            let Some(login) = with(|s| s.pending_login.take()) else { return };
            match name {
                "pw-save" => match passwords::remember(&login.origin, &login.username, &login.password) {
                    Ok(()) => toast("Password saved"),
                    Err(e) => toast(&format!("Password not saved: {e}")),
                },
                "pw-never" => passwords::set_never(&login.origin, true),
                _ => {}
            }
        }
        "login-fill" => fill_login(arg.parse().unwrap_or(0)),
        "login-generate" => fill_strong_password(),
        // From Settings only (command() obeys Onyx's own pages, not websites).
        "password-reveal" => {
            if let (Some(source), Ok(id)) = (source, arg.parse::<u64>()) {
                reply(source, "password", json!({ "id": id, "password": passwords::password(id) }));
            }
        }
        "password-delete" => passwords::delete(arg.parse().unwrap_or(0)),
        "password-never-remove" => passwords::set_never(arg, false),
        _ => {}
    }
}

// ---------- Dialogs (drawn by dialog.html) ----------

fn dialog_js(code: &str) {
    let frame = with(|s| s.dialog_view.clone()).and_then(|t| t.browser()).and_then(|b| b.main_frame());
    if let Some(frame) = frame {
        frame.execute_java_script(Some(&CefString::from(code)), Some(&CefString::from("")), 0);
    }
}

/// Shows a dialog card of `width` x `height`, centered in the window, drawn by `code` in dialog.html.
// shortcut: the card doesn't follow window resizes while open; reposition in on_window_bounds_changed if that bothers anyone.
// ---------- Site permissions ----------

/// How to answer the site once the user has decided.
pub enum PermissionAnswer {
    Prompt(PermissionPromptCallback),
    /// Camera, microphone, screen: answered with the kinds that are allowed.
    Media(MediaAccessCallback, u32),
}

impl PermissionAnswer {
    /// `None`: the question was closed without an answer.
    fn give(&self, allow: Option<bool>) {
        match self {
            Self::Prompt(callback) => callback.cont(match allow {
                Some(true) => PermissionRequestResult::ACCEPT,
                Some(false) => PermissionRequestResult::DENY,
                None => PermissionRequestResult::DISMISS,
            }),
            Self::Media(callback, kinds) if allow == Some(true) => callback.cont(*kinds),
            Self::Media(callback, _) => callback.cancel(),
        }
    }
}

/// What is asked for, in words. Prompt and media requests number their kinds differently.
fn permission_wants(prompt: bool, kinds: u32) -> Vec<&'static str> {
    {
        let names: &[(u32, &str)] = match prompt {
            true => &[
                (4, "use your camera"), (2, "move your camera"), (4096, "use your microphone"), (256, "know your location"),
                (32768, "show notifications"), (16, "read your clipboard"), (8192, "control MIDI devices"),
                (16384, "download several files"), (128, "see your installed fonts"), (8388608, "manage windows on all your screens"),
                (2048, "know when you are away from the computer"), (16777216, "edit files on this computer"),
                (65536, "capture your keyboard"), (131072, "hide and lock your mouse pointer"), (268435456, "use motion sensors"),
                (67108864 | 33554432 | 134217728, "connect to devices on your local network"),
            ],
            false => &[(1, "use your microphone"), (2, "use your camera"), (4 | 8, "share your screen")],
        };
        // Anything Onyx has no words for makes the whole request unknown (and refused): never allow more than was shown.
        if kinds & !names.iter().fold(0, |all, (bit, _)| all | bit) != 0 {
            return Vec::new();
        }
        names.iter().filter(|(bit, _)| kinds & bit != 0).map(|(_, name)| *name).collect()
    }
}

/// origin -> ("p4096" or "m3": the kind of request and its kinds) -> allowed.
type Permissions = std::collections::HashMap<String, std::collections::HashMap<String, bool>>;
const PERMISSIONS_FILE: &str = "permissions.json";

/// A site asks for something: answer as the user did before for this site, or ask them.
pub fn ask_permission(browser: i32, origin: String, kinds: u32, private: bool, answer: PermissionAnswer) {
    let prompt = matches!(answer, PermissionAnswer::Prompt(_));
    let wants = permission_wants(prompt, kinds);
    let words = if wants.is_empty() { "do something Onyx doesn't know (refused)".to_string() } else { wants.join(", ") };
    crate::activity::note(browser, format!("Asked to {words}."), format!("permission request from {origin}: {} kinds={kinds:#x}", if prompt { "prompt" } else { "media" }));
    let key = format!("{}{kinds}", if prompt { "p" } else { "m" });
    let site = origin.trim_end_matches('/').to_string();
    let saved = store::load::<Permissions>(PERMISSIONS_FILE).and_then(|p| p.get(&site)?.get(&key).copied());
    // Something Onyx can't describe is refused rather than asked about blindly; one question at a time.
    if wants.is_empty() || with(|s| s.permission.is_some()) {
        return answer.give(wants.is_empty().then_some(false));
    }
    if let Some(allowed) = saved.filter(|_| !private) {
        return answer.give(Some(allowed));
    }
    show_dialog(440, 220, &format!("onyxDialog.permission({})", json!({ "site": site, "wants": wants })));
    with(|s| s.permission = Some((site, key, private, answer)));
}

/// The user's answer; remembered for the site (not from private tabs).
fn answer_permission(allow: bool) {
    let Some((site, key, private, answer)) = with(|s| s.permission.take()) else { return };
    if !private {
        let mut saved = store::load::<Permissions>(PERMISSIONS_FILE).unwrap_or_default();
        saved.entry(site).or_default().insert(key, allow);
        store::flush(); // a save still on its way must not be overtaken by this one's read
        store::save(PERMISSIONS_FILE, &saved);
    }
    answer.give(Some(allow));
    hide_dialog();
}

pub fn permission_dismissed() {
    if with(|s| s.permission.is_some()) {
        hide_dialog();
    }
}

// ---------- Leaked passwords ----------

thread_local! {
    /// The check in progress: lookups still out, passwords checked, lookups that failed, leaked logins.
    static BREACH: RefCell<Option<(Vec<Urlrequest>, usize, usize, usize, Vec<Value>)>> = const { RefCell::new(None) };
}

wrap_urlrequest_client! {
    struct BreachClient {
        // (rest of the password's hash, site, username) for the saved logins that share this lookup.
        logins: Vec<(String, String, String)>,
        body: std::rc::Rc<RefCell<Vec<u8>>>,
    }

    impl UrlrequestClient {
        fn on_download_data(&self, _request: Option<&mut Urlrequest>, data: *const u8, len: usize) {
            let mut body = self.body.borrow_mut();
            if !data.is_null() && len > 0 && body.len() + len <= 1024 * 1024 {
                body.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len) });
            }
        }
        fn on_request_complete(&self, _request: Option<&mut Urlrequest>) {
            let body = self.body.borrow();
            let text = String::from_utf8_lossy(&body);
            let counts = leak_counts(&text, self.logins.iter().map(|l| l.0.as_str()));
            let done = BREACH.with(|b| {
                let mut check = b.borrow_mut();
                let (_, waiting, _, failed, leaked) = check.as_mut()?;
                *waiting -= 1;
                if !text.contains(':') {
                    *failed += self.logins.len(); // no answer from the service
                }
                for ((_, site, user), seen) in self.logins.iter().zip(counts) {
                    if seen > 0 {
                        leaked.push(json!({ "site": site, "user": user, "seen": seen }));
                    }
                }
                if *waiting == 0 { check.take() } else { None }
            });
            if let Some((_, _, checked, failed, leaked)) = done {
                settings_js("breach", json!({ "checked": checked, "failed": failed, "leaked": leaked }));
            }
        }
    }
}

/// How often each hash ending shows up in a pwnedpasswords range answer ("ENDING:COUNT" lines).
fn leak_counts<'a>(answer: &str, endings: impl Iterator<Item = &'a str>) -> Vec<u64> {
    endings
        .map(|ending| {
            answer.lines().find_map(|line| line.trim().split_once(':').filter(|(e, _)| e.eq_ignore_ascii_case(ending))?.1.parse().ok()).unwrap_or(0)
        })
        .collect()
}

/// Settings → Passwords → Check: asks haveibeenpwned.com which saved passwords are in known leaks.
/// Only the first 5 characters of each password's SHA-1 hash leave this computer (k-anonymity), in a
/// request without cookies; the answer lists thousands of endings and the match is made here.
fn check_breaches() {
    use sha1::{Digest, Sha1};
    if BREACH.with(|b| b.borrow().is_some()) {
        return;
    }
    let mut lookups: std::collections::HashMap<String, Vec<(String, String, String)>> = Default::default();
    let mut checked = 0;
    for login in passwords::all() {
        let Some(password) = passwords::password(login.id) else { continue };
        let hash: String = Sha1::digest(password.as_bytes()).iter().map(|b| format!("{b:02X}")).collect();
        lookups.entry(hash[..5].to_string()).or_default().push((hash[5..].to_string(), login.origin, login.username));
        checked += 1;
    }
    if lookups.is_empty() {
        return settings_js("breach", json!({ "checked": 0, "failed": 0, "leaked": [] }));
    }
    let waiting = lookups.len();
    let requests = lookups
        .into_iter()
        .filter_map(|(start, logins)| {
            let request = request_create()?;
            request.set_url(Some(&CefString::from(format!("https://api.pwnedpasswords.com/range/{start}").as_str())));
            request.set_method(Some(&CefString::from("GET")));
            request.set_header_by_name(Some(&CefString::from("Add-Padding")), Some(&CefString::from("true")), 1);
            request.set_flags(1 | 4); // no cache, no stored credentials
            let mut client = BreachClient::new(logins, std::rc::Rc::new(RefCell::new(Vec::new())));
            urlrequest_create(Some(&mut request.clone()), Some(&mut client), None)
        })
        .collect();
    BREACH.with(|b| *b.borrow_mut() = Some((requests, waiting, checked, 0, Vec::new())));
}

// ---------- Screenshots ----------

const SHOT_ID: i32 = 7301;

wrap_dev_tools_message_observer! {
    struct ShotObserver;

    impl DevToolsMessageObserver {
        /// The picture arrives as base64 in DevTools' answer: saved as a PNG in Downloads.
        fn on_dev_tools_method_result(&self, _browser: Option<&mut Browser>, message_id: ::std::os::raw::c_int, success: ::std::os::raw::c_int, result: Option<&[u8]>) {
            use base64::{Engine as _, prelude::BASE64_STANDARD};
            if message_id != SHOT_ID {
                return;
            }
            let png = result
                .filter(|_| success != 0)
                .and_then(|r| serde_json::from_slice::<Value>(r).ok())
                .and_then(|v| BASE64_STANDARD.decode(v["data"].as_str()?).ok());
            let dir = app::downloads_dir();
            let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let file = dir.join(format!("Onyx-screenshot-{seconds}.png"));
            let saved = png.and_then(|bytes| {
                std::fs::create_dir_all(&dir).ok()?;
                std::fs::write(&file, bytes).ok()
            });
            let message = match saved {
                Some(()) => format!("Screenshot saved: {}", file.display()),
                None => "Couldn't take a screenshot of this page".to_string(),
            };
            client::ui_task(move || toast(&message));
        }
    }
}

/// Saves a picture of the whole page in the active tab (not just the part on screen).
fn screenshot() {
    let Some(host) = active_browser().and_then(|b| b.host()) else { return };
    let Some(mut params) = dictionary_value_create() else { return };
    params.set_string(Some(&CefString::from("format")), Some(&CefString::from("png")));
    params.set_bool(Some(&CefString::from("captureBeyondViewport")), 1);
    // The registration must live until the answer comes; the next screenshot replaces it.
    let registration = host.add_dev_tools_message_observer(Some(&mut ShotObserver::new()));
    with(|s| s.shot = registration);
    host.execute_dev_tools_method(SHOT_ID, Some(&CefString::from("Page.captureScreenshot")), Some(&mut params));
}

// ---------- Pages opening tabs ----------

const TABS_KEY: &str = "tabs";

/// A page wants to open `url` in a new tab or window. True: let it (the user said "always" for
/// this site). False: not now; the user is asked unless they said "never", and a yes opens the
/// address in a new tab.
pub fn may_open_popup(opener: &Browser, url: &str) -> bool {
    let (id, private) = (opener.identifier(), is_private(opener));
    let page = opener.main_frame().map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
    let Some(site) = passwords::origin_of(&page) else { return true }; // Onyx's own pages and files
    let saved = store::load::<Permissions>(PERMISSIONS_FILE).and_then(|p| p.get(&site)?.get(TABS_KEY).copied()).filter(|_| !private);
    let code = format!("window.open({}) or <a target=\"_blank\">", json!(url));
    let shown: String = url.chars().take(120).collect();
    let (answer, outcome) = match saved {
        Some(true) => (true, "You always allow this site."),
        Some(false) => (false, "You always block this site."),
        None if with(|s| s.popup_ask.is_some() || s.permission.is_some()) => (false, "Blocked: another question was still open."),
        None => {
            // shortcut: a tab opened after a yes can't talk to the page that opened it (some sign-in windows need that); "don't ask again" + Allow gives the site real popups.
            let web = url.starts_with("https://") || url.starts_with("http://");
            let (site, url) = (site.clone(), url.to_string());
            client::ui_task(move || {
                show_dialog(460, 250, &format!("onyxDialog.popup({})", json!({ "site": site, "url": url, "openable": web })));
                with(|s| s.popup_ask = Some((site, url, private)));
            });
            (false, "Onyx asked you first.")
        }
    };
    crate::activity::note(id, format!("Tried to open a new tab ({shown}). {outcome}"), code);
    answer
}

/// The user's answer to "this site wants to open a new tab"; `remember`: don't ask again for this site.
fn answer_popup(allow: bool, remember: bool) {
    let Some((site, url, private)) = with(|s| s.popup_ask.take()) else { return };
    if remember && !private {
        let mut saved = store::load::<Permissions>(PERMISSIONS_FILE).unwrap_or_default();
        saved.entry(site).or_default().insert(TABS_KEY.into(), allow);
        store::save(PERMISSIONS_FILE, &saved);
        store::flush();
    }
    hide_dialog();
    if allow && (url.starts_with("https://") || url.starts_with("http://")) {
        open_tab(&url, private, None, true);
    }
}

/// Milliseconds a proxy ("scheme://[user@]host:port") takes to accept a connection.
fn test_proxy(line: &str) -> Result<u128, String> {
    use std::net::ToSocketAddrs;
    let address = line.split_once("://").map_or(line, |(_, rest)| rest).rsplit('@').next().unwrap_or_default();
    let addr = address.to_socket_addrs().map_err(|_| "address not found".to_string())?.next().ok_or("address not found")?;
    let start = Instant::now();
    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(4)).map_err(|e| e.to_string())?;
    Ok(start.elapsed().as_millis())
}

/// Answers a Settings page, wherever it is open, when the asking page isn't at hand any more.
fn settings_js(kind: &str, data: Value) {
    let pages: Vec<Browser> = with(|s| s.tabs.iter().filter(|t| t.url.contains("/ui/settings.html")).filter_map(|t| t.view.browser()).collect());
    for page in pages {
        reply(&page, kind, data.clone());
    }
}

fn show_dialog(width: i32, height: i32, code: &str) {
    let (Some(window), Some(dialog), Some(view)) = with(|s| (s.window.clone(), s.dialog.clone(), s.dialog_view.clone())) else { return };
    hide_menu();
    let area = window.bounds();
    let (width, height) = (width.min(area.width - 16), height.min(area.height - 16));
    // A dialog asked for before dialog.html loads (Onyx's first start on a Mac) would show as an
    // empty box: dialog.html asks for it again with "dialog-ready" once it can draw it.
    with(|s| s.dialog_code = code.to_string());
    dialog_js(code);
    dialog.set_bounds(Some(&Rect { x: (area.width - width) / 2, y: ((area.height - height) / 2 - 40).max(8), width, height }));
    dialog.set_visible(1);
    view.request_focus();
}

fn hide_dialog() {
    // Closed without an answer (Esc, or the page went away): the site may ask again.
    if let Some((.., answer)) = with(|s| s.permission.take()) {
        answer.give(None);
    }
    with(|s| s.popup_ask = None);
    if let Some(dialog) = with(|s| s.dialog.clone()) {
        dialog.set_visible(0);
    }
    with(|s| s.dialog_code.clear());
    dialog_js("onyxDialog.hide()");
    if let Some(view) = with(|s| s.tabs.iter().find(|t| t.id == s.active).map(|t| t.view.clone())) {
        view.request_focus();
    }
}

/// Called before the window closes: with several tabs open, asks first ("Close all tabs?").
/// True if the window may close now.
pub fn confirm_close() -> bool {
    let (ask, count) = with(|s| (s.confirm_close && !s.close_confirmed && !s.closing, s.tabs.len()));
    if !ask || count < 2 {
        return true;
    }
    show_dialog(440, 200, &format!("onyxDialog.closeAll({count})"));
    false
}

/// Offers to bring bookmarks and history over from the other browsers on this computer: once
/// on first start, or any time from Settings (`asked`).
fn offer_migration(asked: bool) {
    if !asked && store::load::<bool>("migrated.json").is_some() {
        return;
    }
    std::thread::spawn(move || {
        let sources = migrate::detect();
        let icons = migrate::icons(&sources);
        let list: Vec<Value> =
            sources.iter().zip(icons).map(|(s, icon)| json!({ "id": s.id, "name": s.name, "icon": icon })).collect();
        client::ui_task(move || {
            if list.is_empty() && !asked {
                store::save("migrated.json", &true); // nothing to move in from
                return;
            }
            show_dialog(460, 340, &format!("onyxDialog.migrate({})", json!(list)));
        });
    });
}

fn run_migration(id: String) {
    std::thread::spawn(move || {
        let result = migrate::import(&id);
        client::ui_task(move || {
            let reply = match result {
                Ok(imported) => {
                    let visits = imported.history.len();
                    store::import_history(imported.history);
                    store::save("migrated.json", &true);
                    // Save the decrypted logins into Onyx's own (re-encrypted) password store.
                    let mut passwords = 0;
                    for (origin, username, password) in &imported.logins {
                        match passwords::check(origin, username, password) {
                            passwords::Saved::Same => {}
                            _ if passwords::remember(origin, username, password).is_ok() => passwords += 1,
                            _ => {}
                        }
                    }
                    let marks: Vec<Value> =
                        imported.bookmarks.iter().map(|b| json!({ "url": b.url, "title": b.title, "time": b.time })).collect();
                    json!({ "bookmarks": marks, "history": visits, "passwords": passwords, "locked": imported.locked })
                }
                Err(error) => json!({ "error": error }),
            };
            dialog_js(&format!("onyxDialog.migrated({reply})"));
        });
    });
}

/// Settings → Migrate → From your Google account: the user picks the files Google let them
/// download (see google.rs); Onyx reads them and adds what's new.
fn import_from_google() {
    let Some(host) = active_browser().and_then(|b| b.host()) else { return };
    let mut filters = CefStringList::new();
    for filter in [".zip", ".csv", ".html", ".json"] {
        filters.append(filter);
    }
    let title = CefString::from("Choose the files you downloaded from Google");
    host.run_file_dialog(FileDialogMode::OPEN_MULTIPLE, Some(&title), None, Some(&mut filters), Some(&mut GoogleFiles::new()));
}

wrap_run_file_dialog_callback! {
    struct GoogleFiles;

    impl RunFileDialogCallback {
        fn on_file_dialog_dismissed(&self, file_paths: Option<&mut CefStringList>) {
            let paths: Vec<std::path::PathBuf> = file_paths.map(client::strings).unwrap_or_default().into_iter().map(Into::into).collect();
            if paths.is_empty() {
                return; // cancelled
            }
            std::thread::spawn(move || {
                let result = google::read(&paths);
                client::ui_task(move || show_dialog(460, 340, &format!("onyxDialog.imported({})", google_reply(result))));
            });
        }
    }
}

fn google_reply(result: Result<google::FromGoogle, String>) -> Value {
    let read = match result {
        Ok(read) => read,
        Err(error) => return json!({ "error": error }),
    };
    if read.bookmarks.is_empty() && read.history.is_empty() && read.logins.is_empty() {
        return json!({ "error": "None of these files is one of Google's exports. Choose the passwords CSV from Google Password Manager, and the Google Takeout download (the .zip itself, or Bookmarks.html and BrowserHistory.json from its Chrome folder)." });
    }
    let (mut passwords, mut failed) = (0, 0);
    for (origin, username, password) in &read.logins {
        match passwords::check(origin, username, password) {
            passwords::Saved::Same => {}
            _ if passwords::remember(origin, username, password).is_ok() => passwords += 1,
            _ => failed += 1,
        }
    }
    let history = read.history.len();
    store::import_history(read.history);
    let marks: Vec<Value> = read.bookmarks.iter().map(|b| json!({ "url": b.url, "title": b.title, "time": b.time })).collect();
    json!({ "bookmarks": marks, "history": history, "passwords": passwords, "failed": failed, "csv": !read.logins.is_empty(), "unknown": read.unknown })
}

// ---------- Menus (drawn by menu.html, see menus.rs) ----------

fn menu_js(code: &str) {
    let frame = with(|s| s.menu_view.clone()).and_then(|t| t.browser()).and_then(|b| b.main_frame());
    if let Some(frame) = frame {
        frame.execute_java_script(Some(&CefString::from(code)), Some(&CefString::from("")), 0);
    }
}

/// Opens menu `key` with `items` (JSON for menu.html) at `bounds`, kept inside the window.
pub fn show_menu(key: &str, items: &Value, mut bounds: Rect, align_right: bool) {
    let (Some(window), Some(menu), Some(view)) = with(|s| (s.window.clone(), s.menu.clone(), s.menu_view.clone())) else { return };
    hide_suggest();
    // Clicking the button of the menu that just closed (on that click) closes it, rather than reopening it.
    let just_closed = with(|s| s.menu_closed.as_ref().is_some_and(|(k, at)| k == key && at.elapsed().as_millis() < 350));
    if just_closed {
        return;
    }
    let area = window.bounds();
    if align_right {
        bounds.x -= bounds.width;
    }
    bounds.x = bounds.x.clamp(4, (area.width - bounds.width - 4).max(4));
    if bounds.y + bounds.height > area.height - 4 {
        bounds.y = (bounds.y - bounds.height).max(4); // no room below: open upwards
    }
    bounds.height = bounds.height.min(area.height - 8);
    menu_js(&format!("onyxMenu.show({items})"));
    menu.set_bounds(Some(&bounds));
    // The Shields panel appears once it has drawn and sent its height ("menu-size"), not as an empty box.
    if key == "shieldmenu" {
        with(|s| s.menu_open = Some(key.to_string()));
        return;
    }
    menu.set_visible(1);
    // The saved-logins menu leaves focus in the login field, so typing keeps working.
    if key != "logins" {
        view.request_focus();
    }
    with(|s| s.menu_open = Some(key.to_string()));
}

/// Live address-bar suggestions in the menu overlay. Row height must match .sug in menu.html.
const SUGGEST_ROW: i32 = 34;

/// Draws suggestions under the address field (`point` = field bottom-left, window coords) without
/// taking focus, so the user keeps typing. Called fresh on each keystroke; stays visible between.
fn show_suggest(point: Point, width: i32, rows: &Value, count: usize, sel: i32) {
    if count == 0 {
        return hide_suggest();
    }
    let (Some(window), Some(suggest)) = with(|s| (s.window.clone(), s.suggest.clone())) else { return };
    let area = window.bounds();
    let width = width.clamp(240, (area.width - 8).max(240));
    let height = (count as i32 * SUGGEST_ROW + 12).min(area.height - 8);
    let x = point.x.clamp(4, (area.width - width - 4).max(4));
    let y = point.y.clamp(4, (area.height - height - 4).max(4));
    suggest_js(&format!("onyxMenu.suggest({rows}, {sel})"));
    suggest.set_bounds(Some(&Rect { x, y, width, height }));
    suggest.set_visible(1);
    with(|s| s.suggest_open = true);
}

fn suggest_js(code: &str) {
    let frame = with(|s| s.suggest_view.clone()).and_then(|t| t.browser()).and_then(|b| b.main_frame());
    if let Some(frame) = frame {
        frame.execute_java_script(Some(&CefString::from(code)), Some(&CefString::from("")), 0);
    }
}

/// Hides the suggestions overlay. Leaves focus where it is (the address bar keeps it).
fn hide_suggest() {
    if !with(|s| std::mem::replace(&mut s.suggest_open, false)) {
        return;
    }
    if let Some(suggest) = with(|s| s.suggest.clone()) {
        suggest.set_visible(0);
    }
    suggest_js("onyxMenu.hide()");
}

/// Focus went elsewhere: close the menu, unless it was opened again (and focused) since.
pub fn menu_lost_focus() {
    if with(|s| s.menu_view.clone()).is_some_and(|v| v.has_focus() == 0) {
        hide_menu();
    }
}

/// Closes the menu without choosing anything.
pub fn hide_menu() {
    if hide_menu_keeping_context() {
        menus::cancel_context();
    }
}

/// Closes the menu; a page's context menu still waits for menus::run. False if none was open.
fn hide_menu_keeping_context() -> bool {
    let Some(key) = with(|s| s.menu_open.take()) else { return false };
    with(|s| s.menu_closed = Some((key, Instant::now())));
    if let Some(menu) = with(|s| s.menu.clone()) {
        menu.set_visible(0);
    }
    menu_js("onyxMenu.hide()");
    // Keys go back to the page.
    if let Some(view) = with(|s| s.tabs.iter().find(|t| t.id == s.active).map(|t| t.view.clone())) {
        view.request_focus();
    }
    true
}

// ---------- Side panel ----------

fn sidebar_js(code: &str) {
    let frame = with(|s| s.sidebar.clone()).and_then(|t| t.browser()).and_then(|b| b.main_frame());
    if let Some(frame) = frame {
        frame.execute_java_script(Some(&CefString::from(code)), Some(&CefString::from("")), 0);
    }
}

/// Opens `target` (history, bookmarks, downloads or a web address) in the side panel, or closes
/// the panel if it already shows it.
fn toggle_panel(target: &str) {
    let open = with(|s| s.panel_target.clone());
    let target = if open == target || target.is_empty() { String::new() } else { target.to_string() };
    let url = match target.as_str() {
        "" => None,
        "history" | "bookmarks" | "downloads" => Some(format!("{}?panel#{target}", ui_url("library.html"))),
        "activity" => Some(ui_url("activity.html")),
        "tabs" => Some(ui_url("tabs.html")),
        "notes" => Some(ui_url("notes.html")),
        web if web.starts_with("https://") || web.starts_with("http://") => Some(web.to_string()),
        _ => return,
    };
    with(|s| s.panel_target = target.clone());
    // A closed panel's site stays loaded (it reopens where it was) but must not keep playing sound.
    if let Some(host) = with(|s| s.panel_view.clone()).and_then(|v| v.browser()).and_then(|b| b.host()) {
        host.set_audio_muted(url.is_none() as i32);
    }
    if let Some(url) = url {
        match with(|s| s.panel_view.clone()) {
            Some(view) => {
                if let Some(frame) = view.browser().and_then(|b| b.main_frame()) {
                    frame.load_url(Some(&CefString::from(url.as_str())));
                }
            }
            None => {
                let mut panel_client = client::OnyxClient::new(client::Kind::Content);
                let view = browser_view_create(
                    Some(&mut panel_client),
                    Some(&CefString::from(url.as_str())),
                    Some(&BrowserSettings { background_color: 0xFF0B0B0D, ..Default::default() }),
                    renderer_extra_info().as_mut(),
                    None,
                    Some(&mut client::OnyxBrowserViewDelegate::new(false, false)),
                );
                if let (Some(view), Some(panel)) = (view, with(|s| s.side_panel.clone())) {
                    panel.add_child_view(Some(&mut View::from(&view)));
                    with(|s| s.panel_view = Some(view));
                }
            }
        }
    }
    relayout();
    sidebar_js(&format!("onyxSidebar.active({})", json!(target)));
}

/// First tabs: the last session, or a new tab page.
fn open_startup_tabs() {
    if let Some((n, proxy)) = crate::app::instance() {
        let message = match proxy {
            Some(proxy) => format!("Instance {n} · through {proxy}"),
            None => format!("Instance {n} · own logins and cookies, same IP address"),
        };
        client::ui_task_later(1500, move || toast(&message));
    }
    let session: Option<Session> = if with(|s| s.startup == "restore") { store::load("session.json") } else { None };
    match session.filter(|s| !s.tabs.is_empty()) {
        Some(session) => {
            // Only the tab you were on and pinned tabs (mail, music) load now; the rest when you click them.
            for (url, pinned) in &session.tabs {
                let url = if url.is_empty() { new_tab_url(false) } else { to_url(url, &engine()) };
                let Some(view) = content_view(&url, None) else { continue };
                let site = store::site_of(&url).unwrap_or_default();
                let mut tab = new_tab_entry(view, &url, false);
                tab.title = store::title_of(&url).unwrap_or_else(|| if site.is_empty() { "New Tab".into() } else { site.clone() });
                tab.favicon = store::icons(&[&site]).remove(&site).unwrap_or_default();
                (tab.pinned, tab.waiting, tab.loading) = (*pinned, true, false);
                with(|s| s.tabs.push(tab));
            }
            let active = with(|s| s.tabs.get(session.active).or(s.tabs.first()).map(|t| t.id));
            active.into_iter().for_each(activate);
            let pinned: Vec<u32> = with(|s| s.tabs.iter().filter(|t| t.pinned).map(|t| t.id).collect());
            pinned.into_iter().for_each(load_waiting);
        }
        None if with(|s| s.launch_urls.is_empty()) => new_tab(&new_tab_url(false)),
        None => {}
    }
    for url in with(|s| std::mem::take(&mut s.launch_urls)) {
        new_tab(&url);
    }
}

/// Links Onyx was started with: by the desktop, another app, or as the default browser.
pub fn launch_urls(cmd: &CommandLine, dir: &std::path::Path) -> Vec<String> {
    let mut list = CefStringList::new();
    cmd.arguments(Some(&mut list));
    client::strings(&mut list).iter().filter_map(|arg| launch_url(arg, dir)).collect()
}

/// Only web pages and local files: never javascript:, data: or Onyx's own pages from outside.
fn launch_url(arg: &str, dir: &std::path::Path) -> Option<String> {
    let lower = arg.to_ascii_lowercase();
    let url = if lower.starts_with("http://") || lower.starts_with("https://") {
        arg.to_string()
    } else {
        // A file: link is rebuilt from the real path like any other file, so odd spellings
        // (FILE:, /./, localhost) can't slip an Onyx page past the check below.
        let path = if lower.starts_with("file://") {
            let rest = arg[7..].strip_prefix("localhost").unwrap_or(&arg[7..]);
            let path = String::from_utf8(percent_decode(&rest[..rest.find(['?', '#']).unwrap_or(rest.len())])).ok()?;
            if cfg!(windows) { path.trim_start_matches('/').to_string() } else { path }
        } else {
            arg.to_string()
        };
        let path = std::fs::canonicalize(dir.join(path)).ok()?;
        let path = path.to_string_lossy().replace('\\', "/");
        let path = path.trim_start_matches("//?/").to_string(); // Windows' long-path prefix
        let path = if path.starts_with('/') { path } else { format!("/{path}") };
        format!("file://{}", encode(&path, "/:"))
    };
    (!is_ui_url(&url)).then_some(url)
}

/// A second launch (a link clicked in another app) hands its links to the running Onyx.
pub fn relaunched(urls: Vec<String>) {
    let Some(window) = with(|s| s.window.clone()) else { return };
    if urls.is_empty() {
        new_tab(&new_tab_url(false));
    }
    for url in urls {
        new_tab(&url);
    }
    window.activate();
}

/// Fresh renderer settings for a new tab: what the page-start scripts should do.
fn renderer_extra_info() -> Option<DictionaryValue> {
    renderer::to_dictionary(&shields::config())
}

fn private_context() -> Option<RequestContext> {
    if let Some(context) = with(|s| s.private_context.clone()) {
        return Some(context);
    }
    // No cache path: cookies, storage and cache stay in memory.
    let context = request_context_create_context(Some(&RequestContextSettings::default()), None)?;
    app::set_privacy_prefs(&context);
    with(|s| s.private_context = Some(context.clone()));
    Some(context)
}

pub fn new_tab(url: &str) {
    open_tab(url, false, None, true);
}

/// Opens `url` in a new tab at `position` (default: the end).
pub fn open_tab(url: &str, private: bool, position: Option<usize>, focus: bool) {
    // From a container tab (a link opened in a new tab): the new tab shares its session.
    let from = with(|s| s.tabs.iter().find(|t| t.id == s.active && t.container > 0).map(|t| (t.container, t.view.clone())));
    let inherited = from.filter(|_| private).and_then(|(n, view)| Some((n, view.browser()?.host()?.request_context()?)));
    let container = inherited.as_ref().map(|(n, _)| *n);
    let context = match inherited {
        Some((_, context)) => Some(context),
        None if private => private_context(),
        None => None,
    };
    open_tab_in(url, private, position, focus, context, container.unwrap_or(0));
}

/// A new container tab: its own in-memory session, optionally through its own proxy ("scheme://host:port").
fn open_container(url: &str, proxy: Option<&str>) {
    let Some(context) = request_context_create_context(Some(&RequestContextSettings::default()), None) else { return };
    app::set_privacy_prefs(&context);
    if let (Some(server), Some(dict), Some(mut value)) = (proxy, dictionary_value_create(), value_create()) {
        dict.set_string(Some(&CefString::from("mode")), Some(&CefString::from("fixed_servers")));
        dict.set_string(Some(&CefString::from("server")), Some(&CefString::from(server)));
        value.set_dictionary(Some(&mut dict.clone()));
        let mut error = CefString::from("");
        if context.set_preference(Some(&CefString::from("proxy")), Some(&mut value), Some(&mut error)) == 0 {
            // Never open it without the proxy the user asked for.
            eprintln!("Onyx: could not set the container's proxy: {error}");
            toast("Couldn't use that proxy, so no tab was opened");
            return;
        }
    }
    let n = with(|s| {
        s.containers += 1;
        s.containers
    });
    open_tab_in(url, true, None, true, Some(context), n);
}

/// A view for a tab's page. Chromium starts the page once the view is in the window.
fn content_view(url: &str, mut context: Option<RequestContext>) -> Option<BrowserView> {
    let mut tab_client = client::OnyxClient::new(client::Kind::Content);
    browser_view_create(
        Some(&mut tab_client),
        Some(&CefString::from(url)),
        // Dark background, not CEF's default white, so switching to or opening a tab doesn't flash
        // white before the page paints.
        Some(&BrowserSettings { background_color: 0xFF0B0B0D, ..Default::default() }),
        renderer_extra_info().as_mut(),
        context.as_mut(),
        Some(&mut client::OnyxBrowserViewDelegate::new(false, false)),
    )
}

/// Loads a restored tab that has not been opened yet.
fn load_waiting(id: u32) {
    let Some((url, muted, active)) = with(|s| s.tabs.iter().find(|t| t.id == id && t.waiting).map(|t| (t.url.clone(), t.muted, s.active == id))) else { return };
    // A fresh view: the old one was made with the Shields settings of start-up.
    let Some(view) = content_view(&url, None) else { return };
    let content = with(|s| {
        if let Some(tab) = s.tabs.iter_mut().find(|t| t.id == id) {
            (tab.view, tab.waiting, tab.loading) = (view.clone(), false, true);
        }
        s.content.clone()
    });
    if let Some(content) = content {
        content.add_child_view(Some(&mut View::from(&view)));
    }
    if !active {
        view.set_visible(0);
    }
    if let Some(host) = view.browser().and_then(|b| b.host()).filter(|_| muted) {
        host.set_audio_muted(1);
    }
}

fn open_tab_in(url: &str, private: bool, position: Option<usize>, focus: bool, context: Option<RequestContext>, container: u32) {
    if let Some(view) = content_view(url, context) {
        add_tab_view(view, url, private, position, focus);
        if container > 0 {
            with(|s| {
                let id = s.next_id; // the tab add_tab_view just made
                if let Some(tab) = s.tabs.iter_mut().find(|t| t.id == id) {
                    tab.container = container;
                    tab.title = format!("Container {container}");
                }
            });
            render();
        }
    }
}

/// Puts a tab to sleep: its page is unloaded and Onyx's small stand-in page takes its place.
/// Going back to the tab wakes it (activate). Not for private tabs or Onyx's own pages.
fn sleep_tab(id: u32) {
    let Some((view, url, title)) = with(|s| s.tabs.iter().find(|t| t.id == id && !t.private && t.url.starts_with("http")).map(|t| (t.view.clone(), t.url.clone(), t.title.clone()))) else { return };
    if let Some(frame) = view.browser().and_then(|b| b.main_frame()) {
        frame.load_url(Some(&CefString::from(stopped_url("sleep", &url, &title).as_str())));
    }
}

fn is_asleep(url: &str) -> bool {
    ui_page(url).is_some_and(|page| page.starts_with("stopped.html?sleep"))
}

/// Tabs nobody looked at for this long are put to sleep, when the preference is on.
const SLEEP_AFTER: std::time::Duration = std::time::Duration::from_secs(30 * 60);

fn sleep_unused_tabs() {
    let ids: Vec<u32> = with(|s| {
        if !s.sleep_tabs {
            return Vec::new();
        }
        let unused = |t: &&Tab| t.id != s.active && !t.pinned && !t.private && t.audible.is_empty() && !t.loading && t.url.starts_with("http") && t.last_active.elapsed() > SLEEP_AFTER;
        s.tabs.iter().filter(unused).map(|t| t.id).collect()
    });
    ids.into_iter().for_each(sleep_tab);
}

/// The tab's group gets a name no other group has ("Group 2"...).
fn new_group_name(s: &State) -> String {
    (1..).map(|n| format!("Group {n}")).find(|name| !s.tabs.iter().any(|t| &t.group == name)).unwrap_or_default()
}

/// Puts a tab in a group ("" takes it out), next to the group's other tabs.
fn set_group(id: u32, group: &str) {
    let group: String = group.trim().chars().filter(|c| !c.is_control()).take(24).collect();
    let to = with(|s| {
        let last = s.tabs.iter().rposition(|t| t.id != id && !group.is_empty() && t.group == group);
        if let Some(tab) = s.tabs.iter_mut().find(|t| t.id == id) {
            tab.group = group.clone();
        }
        let from = s.tabs.iter().position(|t| t.id == id)?;
        last.map(|last| if from < last { last } else { last + 1 })
    });
    match to {
        Some(index) => move_tab(id, index),
        None => render(),
    }
}

fn new_tab_entry(view: BrowserView, url: &str, private: bool) -> Tab {
    let id = with(|s| {
        s.next_id += 1;
        s.next_id
    });
    Tab {
        id,
        view,
        title: if private { "Private Tab" } else { "New Tab" }.into(),
        url: url.into(),
        favicon: String::new(),
        loading: true,
        pinned: false,
        muted: false,
        waiting: false,
        audible: Vec::new(),
        private,
        container: 0,
        group: String::new(),
        last_active: Instant::now(),
    }
}

pub fn add_tab_view(view: BrowserView, url: &str, private: bool, position: Option<usize>, focus: bool) {
    let tab = new_tab_entry(view.clone(), url, private);
    let id = tab.id;
    let content = with(|s| {
        let at = position.unwrap_or(s.tabs.len()).min(s.tabs.len());
        s.tabs.insert(at, tab);
        s.content.clone()
    });
    if let Some(content) = content {
        content.add_child_view(Some(&mut View::from(&view)));
    }
    if focus || with(|s| s.tabs.len() == 1) {
        activate(id);
    } else {
        view.set_visible(0);
        render();
    }
}

/// Index right after the active tab: where tabs opened from a page go.
pub fn after_active() -> Option<usize> {
    with(|s| s.tabs.iter().position(|t| t.id == s.active).map(|i| i + 1))
}

pub fn activate(id: u32) {
    let asleep = with(|s| {
        // Both the tab being left and the one coming to the front count as just used.
        let (leaving, now) = (s.active, Instant::now());
        s.tabs.iter_mut().filter(|t| t.id == id || t.id == leaving).for_each(|t| t.last_active = now);
        s.tabs.iter().find(|t| t.id == id && is_asleep(&t.url)).map(|t| t.view.clone())
    });
    if let Some(browser) = asleep.and_then(|view| view.browser()) {
        // Back to the page it stood in for (its place in history is kept); if that is gone, load it again.
        if browser.can_go_back() != 0 {
            browser.go_back();
        } else if let Some(frame) = browser.main_frame() {
            let url = display_url(&client::owned(frame.url()));
            frame.load_url(Some(&CefString::from(url.as_str())));
        }
    }
    with(|s| s.active = id);
    load_waiting(id);
    let tabs: Vec<(u32, BrowserView, bool)> = with(|s| {
        s.tabs.iter().map(|t| (t.id, t.view.clone(), is_ui_url(&t.url) && display_url(&t.url).is_empty())).collect()
    });
    for (tab_id, view, is_ntp) in tabs {
        let visible = tab_id == id;
        view.set_visible(visible as i32);
        if let Some(host) = view.browser().and_then(|b| b.host()) {
            host.was_hidden((!visible) as i32); // background tabs throttle timers and rendering
        }
        if visible {
            if is_ntp { focus_address_bar() } else { view.request_focus() }
        }
    }
    render();
}

/// Closing goes through CEF so pages finish cleanly; client::do_close then removes the tab.
pub fn close_tab(id: u32) {
    let Some(view) = with(|s| s.tabs.iter().find(|t| t.id == id).map(|t| t.view.clone())) else { return };
    match view.browser().and_then(|b| b.host()) {
        Some(host) => host.close_browser(1),
        None => remove_tab(id),
    }
}

/// Takes the tab out of the window. Closes the window after the last tab.
pub fn remove_tab(id: u32) {
    let (removed, next, content, window, closing) = with(|s| {
        let index = s.tabs.iter().position(|t| t.id == id);
        let removed = index.map(|i| s.tabs.remove(i));
        if let Some(browser) = removed.as_ref().and_then(|t| t.view.browser()) {
            crate::activity::forget(browser.identifier());
        }
        if let Some(tab) = removed.as_ref().filter(|t| !t.private && !s.closing && t.url.starts_with("http")) {
            s.closed.push(tab.url.clone());
            let extra = s.closed.len().saturating_sub(MAX_CLOSED);
            s.closed.drain(..extra);
        }
        if !s.tabs.iter().any(|t| t.private) {
            s.private_context = None; // the private session ends with its last tab
        }
        let next = index.and_then(|i| s.tabs.get(i.min(s.tabs.len().saturating_sub(1)))).map(|t| t.id);
        (removed, next, s.content.clone(), s.window.clone(), s.closing)
    });
    let Some(removed) = removed else { return };
    if let Some(browser) = removed.view.browser() {
        shields::reset_page(browser.identifier());
    }
    if let Some(content) = content.filter(|_| !removed.waiting) {
        content.remove_child_view(Some(&mut View::from(&removed.view)));
    }
    match next {
        Some(next) if !closing => {
            if with(|s| s.active == id) { activate(next) } else { render() }
        }
        Some(_) => {}
        None => {
            if let Some(window) = &window {
                client::save_window_size(window);
            }
            with(|s| s.closing = true);
            if let Some(window) = window {
                window.close();
            }
        }
    }
}

/// Starts closing every tab; the window closes when the last one is gone.
pub fn close_all_tabs() -> bool {
    let views: Vec<BrowserView> = with(|s| {
        s.closing = true;
        s.tabs.retain(|t| !t.waiting); // no page to wait for
        // The menu and dialog float over the window and aren't closed with it: without this
        // their pages stay open and Onyx never quits.
        s.tabs.iter().map(|t| t.view.clone()).chain(s.menu_view.clone()).chain(s.suggest_view.clone()).chain(s.dialog_view.clone()).collect()
    });
    for view in &views {
        if let Some(host) = view.browser().and_then(|b| b.host()) {
            host.close_browser(1);
        }
    }
    with(|s| s.tabs.is_empty())
}

pub fn tab_id(browser: &Browser) -> Option<u32> {
    let id = browser.identifier();
    with(|s| {
        s.tabs
            .iter()
            .find(|t| t.view.browser().is_some_and(|b| b.identifier() == id))
            .map(|t| t.id)
    })
}

pub fn is_private(browser: &Browser) -> bool {
    let id = tab_id(browser);
    with(|s| s.tabs.iter().any(|t| Some(t.id) == id && t.private))
}

pub fn update_tab(browser: &Browser, change: impl FnOnce(&mut Tab)) {
    let Some(id) = tab_id(browser) else { return };
    with(|s| s.tabs.iter_mut().find(|t| t.id == id).map(change));
    render();
}

fn tab_browser(id: u32) -> Option<Browser> {
    with(|s| s.tabs.iter().find(|t| t.id == id).map(|t| t.view.clone())).and_then(|v| v.browser())
}

fn active_browser() -> Option<Browser> {
    tab_browser(with(|s| s.active))
}

/// Moves tab `id` to `index`. Pinned tabs stay in front of the others.
fn move_tab(id: u32, index: usize) {
    with(|s| {
        let Some(from) = s.tabs.iter().position(|t| t.id == id) else { return };
        let tab = s.tabs.remove(from);
        let pinned = s.tabs.iter().filter(|t| t.pinned).count();
        let to = if tab.pinned { index.min(pinned) } else { index.clamp(pinned, s.tabs.len()) };
        s.tabs.insert(to, tab);
    });
    render();
}

fn set_pinned(id: u32, pinned: bool) {
    with(|s| s.tabs.iter_mut().find(|t| t.id == id).map(|t| t.pinned = pinned));
    // Pinned tabs go to the end of the pinned group, unpinned ones to the start of the rest.
    let at = with(|s| s.tabs.iter().filter(|t| t.pinned && t.id != id).count());
    move_tab(id, at);
}

fn close_many(ids: Vec<u32>) {
    ids.into_iter().for_each(close_tab);
}

// ---------- Toolbar ----------

fn toolbar_js(code: &str) {
    let frame = with(|s| s.toolbar.clone()).and_then(|t| t.browser()).and_then(|b| b.main_frame());
    if let Some(frame) = frame {
        frame.execute_java_script(Some(&CefString::from(code)), Some(&CefString::from("")), 0);
    }
}

/// Sends data to one of Onyx's own pages: it arrives in window.onyxReceive(kind, data).
fn reply(browser: &Browser, kind: &str, data: Value) {
    if let Some(frame) = browser.main_frame() {
        let code = format!("window.onyxReceive && onyxReceive({}, {data})", json!(kind));
        frame.execute_java_script(Some(&CefString::from(code.as_str())), Some(&CefString::from("")), 0);
    }
}

/// Sends an Onyx page the saved icons of these sites (comma-separated).
pub fn send_icons(page: &Browser, sites: &str) {
    reply(page, "icons", page_data("icons", sites));
}

fn zoom_percent(browser: &Browser) -> f64 {
    let level = browser.host().map(|h| h.zoom_level()).unwrap_or(0.0);
    (1.2f64.powf(level) * 100.0).round()
}

/// Sends the full tab list to the toolbar page, and keeps the session file up to date.
pub fn render() {
    forget_closed_sites();
    sleep_unused_tabs();
    let (tabs, active_id, maximized, session) = with(|s| {
        let tabs: Vec<_> = s
            .tabs
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "url": display_url(&t.url),
                    // The toolbar loads this itself: web and image addresses only, and nothing from
                    // private tabs (its cache is on disk).
                    "favicon": if t.private || !(t.favicon.starts_with("https://") || t.favicon.starts_with("http://") || t.favicon.starts_with("data:image/")) { "" } else { t.favicon.as_str() },
                    "loading": t.loading,
                    "pinned": t.pinned,
                    "muted": t.muted,
                    "audible": !t.audible.is_empty(),
                    "private": t.private,
                    "container": t.container,
                    "asleep": is_asleep(&t.url),
                    "group": t.group,
                    "collapsed": !t.group.is_empty() && s.collapsed.contains(&t.group),
                })
            })
            .collect();
        let active_index = s.tabs.iter().filter(|t| !t.private).position(|t| t.id == s.active).unwrap_or(0);
        let session_tabs: Vec<(String, bool)> =
            s.tabs.iter().filter(|t| !t.private).map(|t| (display_url(&t.url), t.pinned)).collect();
        // Don't save while closing: tabs disappear one by one then.
        let current = Some((session_tabs, active_index));
        let session = (!s.closing && s.started && s.saved_session != current).then(|| {
            s.saved_session = current.clone();
            let (tabs, active) = current.unwrap_or_default();
            Session { tabs, active }
        });
        (tabs, s.active, s.window.as_ref().is_some_and(|w| w.is_maximized() != 0), session)
    });
    if let Some(session) = session {
        store::save("session.json", &session);
    }
    let active = active_browser();
    let page_url = active.as_ref().and_then(|b| b.main_frame()).map(|f| client::owned(f.url())).unwrap_or_default();
    let state = json!({
        "tabs": tabs,
        "active": active_id,
        "canBack": active.as_ref().is_some_and(|b| b.can_go_back() != 0),
        "canForward": active.as_ref().is_some_and(|b| b.can_go_forward() != 0),
        "maximized": maximized,
        "zoom": active.as_ref().map(zoom_percent).unwrap_or(100.0),
        "blocked": active.as_ref().map(|b| shields::blocked_on_page(b.identifier())).unwrap_or(0),
        "shields": shields::enabled_for(&page_url),
        "site": shields::host_of(&page_url).map(|h| shields::registrable_domain(&h)).unwrap_or_default(),
        "search": search_name(&engine()),
        "version": env!("CARGO_PKG_VERSION"),
        "instance": crate::app::instance().map(|(n, proxy)| json!({"n": n, "proxied": proxy.is_some(), "name": crate::app::instance_name()})),
    });
    if with(|s| s.menu_open.as_deref() == Some("menu")) {
        menu_js(&format!("onyxMenu.zoom({})", state["zoom"]));
    }
    toolbar_js(&format!("onyx.render({state})"));
}

/// Copies text (CEF has no clipboard call): the toolbar selects it in a hidden field, then the frame copies.
pub fn copy_text(text: &str) {
    toolbar_js(&format!("onyx.selectForCopy({})", json!(text)));
    if let Some(frame) = with(|s| s.toolbar.clone()).and_then(|t| t.browser()).and_then(|b| b.main_frame()) {
        frame.copy();
    }
    toolbar_js("onyx.endCopy()");
    toast("Link copied");
}

pub fn active_zoom() -> f64 {
    active_browser().as_ref().map(zoom_percent).unwrap_or(100.0)
}

pub fn toast(message: &str) {
    toolbar_js(&format!("onyx.toast({})", json!(message)));
}

pub fn focus_address_bar() {
    if let Some(toolbar) = with(|s| s.toolbar.clone()) {
        toolbar.request_focus();
    }
    toolbar_js("onyx.focusAddress()");
}

pub fn find_result(ordinal: i32, count: i32) {
    toolbar_js(&format!("onyx.findResult({ordinal}, {count})"));
}

pub fn show_dev_tools(browser: &Browser, at: Option<Point>) {
    if let Some(host) = browser.host() {
        let mut devtools_client = client::OnyxClient::new(client::Kind::Content);
        host.show_dev_tools(None, Some(&mut devtools_client), None, at.as_ref());
    }
}

/// Page fullscreen (videos) and F11: the toolbar hides, the page fills the screen.
pub fn set_fullscreen(on: bool) {
    let window = with(|s| {
        s.fullscreen = on;
        s.window.clone()
    });
    if let Some(window) = window {
        window.set_fullscreen(on as i32);
    }
    relayout();
}

fn zoom(browser: &Browser, direction: i32) {
    let current = zoom_percent(browser);
    let next = match direction {
        0 => 100.0,
        d if d > 0 => ZOOM_STEPS.iter().copied().find(|z| *z > current + 0.5).unwrap_or(500.0),
        _ => ZOOM_STEPS.iter().rev().copied().find(|z| *z < current - 0.5).unwrap_or(25.0),
    };
    if let Some(host) = browser.host() {
        host.set_zoom_level((next / 100.0).ln() / 1.2f64.ln());
    }
    client::ui_task(render); // the new level is readable once CEF has applied it
}

/// Applies the preferences the toolbar sent, and keeps a copy for the next start (open_with_saved_prefs).
fn save_prefs(json: &str) {
    apply_prefs(json);
    if let Ok(prefs) = serde_json::from_str::<Value>(json) {
        store::save(PREFS_FILE, &prefs);
    }
}

const PREFS_FILE: &str = "prefs.json";

/// Opens the first tabs as soon as the window exists, with the preferences of last time, instead of
/// waiting for the toolbar page to load and send them. A first start has no copy and does wait.
fn open_with_saved_prefs() {
    let Some(prefs) = store::load::<Value>(PREFS_FILE).filter(Value::is_object) else { return };
    apply_prefs(&prefs.to_string());
    with(|s| s.started = true);
    open_startup_tabs();
}

/// The user's preferences, sent by the toolbar at start and whenever they change.
fn apply_prefs(json: &str) {
    let Ok(prefs) = serde_json::from_str::<Value>(json) else { return };
    let flag = |key: &str| prefs[key].as_bool().unwrap_or(true);
    let config = shields::Config {
        off: prefs["off"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect(),
        gpc: flag("gpc"),
        strip: flag("strip"),
        youtube: flag("youtube"),
        fingerprint: flag("fingerprint"),
        fp_off: prefs["fpOff"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect(),
        seed: shields::session_seed(),
    };
    shields::REJECT_BANNERS.store(prefs["cookieBanners"].as_bool().unwrap_or(true), Ordering::Relaxed);
    // Chromium's own HTTPS-first mode: plain http pages are tried over https first and warned about.
    if let (Some(context), Some(mut on)) = (request_context_get_global_context(), value_create()) {
        on.set_bool(prefs["httpsOnly"].as_bool().unwrap_or(false) as i32);
        let mut error = CefString::from("");
        if context.set_preference(Some(&CefString::from("https_only_mode_enabled")), Some(&mut on), Some(&mut error)) == 0 {
            eprintln!("Onyx: could not set HTTPS-only mode: {error}");
        }
    }
    set_secure_dns(prefs["doh"].as_str().unwrap_or("off"));
    let gestures = prefs["gestures"].as_bool().unwrap_or(false);
    let pip = prefs["pipButton"].as_bool().unwrap_or(true);
    // For page.js; pages get them when they load (client.rs, on_load_start).
    shields::GESTURES.store(gestures, Ordering::Relaxed);
    shields::PIP_BUTTON.store(pip, Ordering::Relaxed);
    let changed = config != shields::config();
    shields::set_config(config);
    static FIRST_PREFS: std::sync::Once = std::sync::Once::new();
    FIRST_PREFS.call_once(|| client::ui_task_later(5000, forget_at_start));
    with(|s| {
        s.search = prefs["search"].as_str().unwrap_or("ddg").into();
        s.startup = prefs["startup"].as_str().unwrap_or("restore").into();
        s.confirm_close = prefs["confirmClose"].as_bool().unwrap_or(true);
        s.save_passwords = prefs["savePasswords"].as_bool().unwrap_or(true);
        s.sleep_tabs = prefs["sleepTabs"].as_bool().unwrap_or(false);
        s.translate_to = prefs["translateTo"].as_str().unwrap_or("en").chars().filter(|c| c.is_ascii_alphabetic() || *c == '-').take(8).collect();
        s.forget = prefs["forget"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
        // Simple mode: the classic Onyx window, without sidebar and bookmarks bar (their settings are kept).
        s.simple = prefs["simple"].as_bool().unwrap_or(false);
        s.sidebar_on = prefs["sidebar"].as_bool().unwrap_or(true) && !s.simple;
    });
    let bar = prefs["bookmarksBar"].as_bool().unwrap_or(true) && !with(|s| s.simple);
    TOOLBAR_HEIGHT.store(TOOLBAR_BASE + if bar { BOOKMARKS_BAR } else { 0 }, Ordering::Relaxed);
    relayout();
    if changed {
        send_renderer_config();
    }
    render();
}

/// Encrypted DNS (DNS over HTTPS): "off", a known provider, or the user's own https:// template.
fn set_secure_dns(choice: &str) {
    let template = match choice {
        "cloudflare" => "https://cloudflare-dns.com/dns-query",
        "quad9" => "https://dns.quad9.net/dns-query",
        "mullvad" => "https://dns.mullvad.net/dns-query",
        own if own.starts_with("https://") && !own.contains(char::is_whitespace) => own,
        _ => "",
    };
    let Some(prefs) = preference_manager_get_global() else { return };
    for (name, text) in [("dns_over_https.mode", if template.is_empty() { "off" } else { "secure" }), ("dns_over_https.templates", template)] {
        let Some(mut value) = value_create() else { continue };
        value.set_string(Some(&CefString::from(text)));
        let mut error = CefString::from("");
        if prefs.set_preference(Some(&CefString::from(name)), Some(&mut value), Some(&mut error)) == 0 {
            eprintln!("Onyx: could not set {name}: {error}");
        }
    }
}

/// A content tab's page process died: say so in the tab, with a way back, instead of a blank page.
pub fn tab_crashed(browser: &Browser) {
    let Some(tab) = tab_id(browser) else { return };
    let Some((url, title)) = with(|s| s.tabs.iter().find(|t| t.id == tab).map(|t| (t.url.clone(), t.title.clone()))) else { return };
    if !url.starts_with("http") {
        return;
    }
    if let Some(frame) = browser.main_frame() {
        frame.load_url(Some(&CefString::from(stopped_url("crash", &url, &title).as_str())));
    }
}

/// Onyx's stand-in page for a tab that crashed or was put to sleep.
fn stopped_url(why: &str, url: &str, title: &str) -> String {
    format!("{}?{why}#{}&{}", ui_url("stopped.html"), encode(url, ""), encode(title, ""))
}

/// "Find in all tabs": every open web page counts its matches and answers on the console
/// (client.rs passes the answers to find_all_report); the list shows shortly after.
fn find_all(text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    with(|s| s.find_all = Some((text.to_string(), Vec::new())));
    let code = format!(
        "(() => {{ const q = {q}.toLowerCase(); const t = (document.body ? document.body.innerText : ''); const l = t.toLowerCase(); let n = 0, i = l.indexOf(q), first = i;          while (i >= 0 && n < 9999) {{ n++; i = l.indexOf(q, i + q.length); }}          console.log({prefix} + JSON.stringify({{ n, near: first < 0 ? '' : t.slice(Math.max(0, first - 30), first + q.length + 50).replace(/\\s+/g, ' ') }})); }})();",
        q = json!(text),
        prefix = json!(FIND_PREFIX),
    );
    let frames: Vec<Frame> = with(|s| s.tabs.iter().filter(|t| t.url.starts_with("http")).filter_map(|t| t.view.browser()).filter_map(|b| b.main_frame()).collect());
    for frame in frames {
        frame.execute_java_script(Some(&CefString::from(code.as_str())), Some(&CefString::from("")), 0);
    }
    client::ui_task_later(700, || {
        let Some((text, mut found)) = with(|s| s.find_all.take()) else { return };
        found.sort_by(|a, b| b.1.cmp(&a.1));
        let items: Vec<Value> = with(|s| {
            found.iter().filter_map(|(tab, n, near)| {
                let t = s.tabs.iter().find(|t| t.id == *tab)?;
                Some(json!({ "title": format!("{} — {n} {}", t.title, if *n == 1 { "match" } else { "matches" }), "url": near, "cmd": format!("find-in-tab {tab} {text}") }))
            }).collect()
        });
        let mut hint = if items.is_empty() { format!("No loaded tab has “{text}”. Try other words") } else { format!("Tabs with “{text}”") };
        let unread = with(|s| s.tabs.iter().filter(|t| t.waiting && t.url.starts_with("http") || is_asleep(&t.url)).count());
        if unread > 0 {
            hint.push_str(&format!(" ({unread} not searched: not loaded yet)"));
        }
        show_dialog(560, 460, &format!("onyxDialog.pick({})", json!({ "hint": hint, "items": items, "free": "find-all " })));
    });
}

/// Console prefix of a tab's answer to "Find in all tabs".
pub const FIND_PREFIX: &str = "onyx-find:";

/// One tab's answer. Only while a search is running, once per tab, and only with matches.
pub fn find_all_report(browser: &Browser, report: &str) {
    let (Some(tab), Ok(answer)) = (tab_id(browser), serde_json::from_str::<Value>(report)) else { return };
    let n = answer["n"].as_u64().unwrap_or(0);
    let near: String = answer["near"].as_str().unwrap_or_default().chars().take(120).collect();
    with(|s| {
        if let Some((_, found)) = s.find_all.as_mut().filter(|(_, found)| n > 0 && !found.iter().any(|f| f.0 == tab)) {
            found.push((tab, n, near));
        }
    });
}

/// "Add selection to notes": the notes live in the Onyx pages' storage, so the toolbar page saves it.
pub fn add_note(note_json: &str) {
    toolbar_js(&format!("onyx.addNote({note_json})"));
    toast("Added to notes");
}

/// Everything Onyx can do, for the command palette (Ctrl+K).
fn palette() -> Vec<Value> {
    let commands = [
        ("New tab", "new"), ("New private tab", "private"), ("New container tab", "container"), ("New container tab through a proxy…", "container-proxy"),
        ("New instance", "new-instance"), ("Reopen closed tab", "reopen"), ("Close tab", "close-active"), ("Search tabs…", "search-tabs"),
        ("Find in all tabs…", "find-all-ask"), ("Find on page…", "find-open"), ("Reader view", "reader"), ("Translate this page", "translate"),
        ("Screenshot of this page", "screenshot"), ("Show this page in the side panel", "panel-page"), ("Put this tab to sleep", "sleep-active"),
        ("Tabs as a list", "panel tabs"), ("Notes", "panel notes"), ("Activity of this site", "panel activity"), ("Bookmark this page", "bookmark"),
        ("History", "open history"), ("Bookmarks", "open bookmarks"), ("Downloads", "open downloads"), ("Settings", "open settings"),
        ("Passwords", "open passwords"), ("Extensions", "extensions"), ("Print…", "print"), ("View page source", "view-source"), ("Developer tools", "devtools"),
        ("Zoom in", "zoom-in"), ("Zoom out", "zoom-out"), ("Reset zoom", "zoom-reset"), ("Reload", "reload"), ("Reload without cache", "hard-reload"),
        ("Clear cookies and cache", "clear-site-data"), ("Panic: close everything and wipe this session", "panic"),
    ];
    commands.iter().map(|(title, cmd)| json!({ "title": title, "url": "", "cmd": cmd })).collect()
}

/// Panic button: no question asked. Cookies, cache, the saved session and the closed-tab list go, then Onyx closes.
/// History, bookmarks and saved passwords stay.
fn panic_close() {
    if let Some(cookies) = cookie_manager_get_global_manager(None) {
        cookies.delete_cookies(None, None, None);
    }
    if let Some(host) = active_browser().and_then(|b| b.host()) {
        host.execute_dev_tools_method(0, Some(&CefString::from("Network.clearBrowserCache")), None);
    }
    let window = with(|s| {
        s.closed.clear();
        s.closing = true; // the session file below must not be written over while tabs close
        s.close_confirmed = true;
        s.window.clone()
    });
    store::save("session.json", &Session::default());
    if let Some(window) = window {
        window.close();
    }
}

/// Cookies turned off for this page's site (a Chromium content setting, kept in the profile).
fn cookies_blocked(browser: &Browser, url: &str) -> bool {
    let u = CefString::from(url);
    browser
        .host()
        .and_then(|h| h.request_context())
        .is_some_and(|c| c.content_setting(Some(&u), Some(&u), ContentSettingTypes::COOKIES) == ContentSettingValues::BLOCK)
}

/// Open pages' renderers get the new settings at once (new tabs get them at creation).
fn send_renderer_config() {
    let frames: Vec<Frame> =
        with(|s| s.tabs.iter().filter_map(|t| t.view.browser()).filter_map(|b| b.main_frame()).collect());
    for frame in frames {
        let Some(mut message) = process_message_create(Some(&CefString::from(renderer::CONFIG_MESSAGE))) else { continue };
        let (Some(args), Some(mut dict)) = (message.argument_list(), renderer_extra_info()) else { continue };
        args.set_dictionary(0, Some(&mut dict));
        frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    }
}

fn open_page(page: &str) {
    open_tab(&to_url(&format!("onyx://{page}"), ""), false, after_active(), true);
}

fn show_in_folder(path: &str) {
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer").arg("/select,").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(target_os = "linux")]
    let result = std::process::Command::new("xdg-open")
        .arg(std::path::Path::new(path).parent().unwrap_or(std::path::Path::new("/")))
        .spawn();
    if let Err(e) = result {
        eprintln!("Onyx: could not open the folder: {e}");
    }
}

// ---------- Shields panel ----------

/// What the Shields panel shows for the active tab.
pub fn shields_panel_data() -> Value {
    let Some(browser) = active_browser() else { return Value::Null };
    let url = browser.main_frame().map(|f| client::owned(f.url())).unwrap_or_default();
    let Some(host) = shields::host_of(&url) else { return json!({ "site": null }) };
    let favicon = with(|s| s.tabs.iter().find(|t| t.id == s.active).map(|t| t.favicon.clone())).unwrap_or_default();
    json!({
        "site": shields::registrable_domain(&host),
        "host": host,
        "on": shields::enabled_for(&url),
        "blocked": shields::blocked_on_page(browser.identifier()),
        "list": shields::blocked_list(browser.identifier()),
        "scripts": scripts_blocked(&browser, &url),
        "cookies": cookies_blocked(&browser, &url),
        "fingerprint": shields::config().fingerprint,
        "private": is_private(&browser),
        // Not for private tabs: the panel is in the normal profile and would fetch and cache the icon there.
        "favicon": if !is_private(&browser) && (favicon.starts_with("https://") || favicon.starts_with("data:image/")) { favicon } else { String::new() },
    })
}

/// JavaScript turned off for this page's site (a Chromium content setting, kept in the profile).
fn scripts_blocked(browser: &Browser, url: &str) -> bool {
    let u = CefString::from(url);
    browser
        .host()
        .and_then(|h| h.request_context())
        .is_some_and(|c| c.content_setting(Some(&u), Some(&u), ContentSettingTypes::JAVASCRIPT) == ContentSettingValues::BLOCK)
}

/// "Forget me when I close this site": erase a site once none of its tabs is open any more.
fn forget_closed_sites() {
    let gone = with(|s| {
        if s.forget.is_empty() && s.forget_open.is_empty() {
            return Vec::new();
        }
        let open = forget_sites_open(s);
        // Only sites still marked: unticking "Forget me" must not erase the site you're on.
        let gone = s.forget_open.iter().filter(|site| s.forget.contains(site) && !open.contains(site)).cloned().collect();
        s.forget_open = open;
        gone
    });
    for site in gone {
        // A few seconds' grace: a sign-in often bounces the tab through another site and back.
        client::ui_task_later(5000, move || {
            if with(|s| s.forget.contains(&site) && !forget_sites_open(s).contains(&site)) {
                clear_site(&site);
            }
        });
    }
}

fn forget_sites_open(s: &State) -> Vec<String> {
    s.tabs
        .iter()
        .filter(|t| !t.private)
        .filter_map(|t| shields::host_of(&t.url).map(|h| shields::registrable_domain(&h)))
        .filter(|site| s.forget.contains(site))
        .collect()
}

/// Is this site marked "Forget me when I close this site"?
pub fn forgets(site: &str) -> bool {
    with(|s| s.forget.iter().any(|f| f == site || site.ends_with(&format!(".{f}"))))
}

/// At start: sites marked "Forget me" that were open when Onyx last quit, and aren't open again.
fn forget_at_start() {
    let sites: Vec<String> = with(|s| s.forget.iter().filter(|site| !forget_sites_open(s).contains(site)).cloned().collect());
    for site in sites {
        clear_site(&site);
    }
}

/// Erases a site's cookies (its subdomains' too) and its storage, cache and service workers.
fn clear_site(site: &str) {
    if let Some(cookies) = cookie_manager_get_global_manager(None) {
        cookies.visit_all_cookies(Some(&mut SiteCookies::new(site.to_string())));
    }
    let Some(host) = with(|s| s.toolbar.clone()).and_then(|t| t.browser()).and_then(|b| b.host()) else { return };
    // Its subdomains' storage too (app.site, mail.site): the ones in history.
    // shortcut: a subdomain never in history (history cleared, or only seen in frames) keeps its storage; track origins per site if that matters.
    let mut origins = vec![format!("https://{site}"), format!("https://www.{site}"), format!("http://{site}"), format!("http://www.{site}")];
    for visit in store::history() {
        if let Some(origin) = crate::passwords::origin_of(&visit.url).filter(|o| o.ends_with(&format!(".{site}")) && !origins.contains(o)) {
            origins.push(origin);
        }
    }
    for origin in origins {
        let Some(mut params) = dictionary_value_create() else { continue };
        params.set_string(Some(&CefString::from("origin")), Some(&CefString::from(origin.as_str())));
        params.set_string(Some(&CefString::from("storageTypes")), Some(&CefString::from("all")));
        host.execute_dev_tools_method(0, Some(&CefString::from("Storage.clearDataForOrigin")), Some(&mut params));
    }
}

/// Is this cookie domain the site or one of its subdomains?
fn cookie_of_site(domain: &str, site: &str) -> bool {
    let domain = domain.trim_start_matches('.').to_ascii_lowercase();
    domain == site || domain.ends_with(&format!(".{site}"))
}

wrap_cookie_visitor! {
    struct SiteCookies {
        site: String,
    }

    impl CookieVisitor {
        fn visit(
            &self,
            cookie: Option<&Cookie>,
            _count: ::std::os::raw::c_int,
            _total: ::std::os::raw::c_int,
            delete_cookie: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if let (Some(cookie), Some(delete)) = (cookie, delete_cookie) {
                *delete = cookie_of_site(&cookie.domain.to_string(), &self.site) as _;
            }
            1
        }
    }
}

/// Data for Onyx's own pages (library, settings, new tab).
fn page_data(kind: &str, arg: &str) -> Value {
    match kind {
        "icons" => json!(store::icons(&arg.split(',').filter(|s| !s.is_empty()).take(200).collect::<Vec<_>>())),
        "shields" => shields_panel_data(),
        "history" => json!(store::history().iter().rev().map(|v| json!({"url": v.url, "title": v.title, "time": v.time})).collect::<Vec<_>>()),
        "topsites" => json!(store::top_sites(8).into_iter().map(|(site, title, _)| json!({"url": format!("https://{site}/"), "site": site, "title": title})).collect::<Vec<_>>()),
        "downloads" => with(|s| {
            json!(s.downloads.iter().rev().map(|d| json!({
                "id": d.id, "name": d.name, "path": d.path, "url": d.url, "received": d.received,
                "total": d.total, "done": d.done, "canceled": d.canceled, "time": d.time,
            })).collect::<Vec<_>>())
        }),
        "activity" => {
            let tab = with(|s| s.tabs.iter().find(|t| t.id == s.active).map(|t| (t.view.browser().map(|b| b.identifier()), t.url.clone())));
            match tab {
                Some((Some(id), url)) => json!({ "site": shields::host_of(&url).unwrap_or_default(), "events": crate::activity::feed(id) }),
                _ => json!({ "site": "", "events": [] }),
            }
        }
        "drm" => json!(crate::app::drm_enabled()),
        "rules" => json!({ "sites": shields::user_rules(), "saved": false }),
        "instance-names" => json!(crate::app::instance_names()),
        "extensions" => json!({ "folders": crate::app::extension_list(), "bad": [], "saved": false }),
        "tabs" => with(|s| {
            let tabs: Vec<Value> = s.tabs.iter().map(|t| json!({ "id": t.id, "title": t.title, "url": t.url, "private": t.private, "pinned": t.pinned, "active": t.id == s.active, "group": t.group, "asleep": is_asleep(&t.url) })).collect();
            json!(tabs)
        }),
        "permissions" => {
            let saved = store::load::<Permissions>(PERMISSIONS_FILE).unwrap_or_default();
            let mut sites: Vec<Value> = saved.iter().map(|(site, kinds)| {
                let list: Vec<Value> = kinds.iter().map(|(key, allowed)| {
                    let kinds = key.get(1..).and_then(|k| k.parse().ok()).unwrap_or(0);
                    let wants = if key == TABS_KEY { vec!["open new tabs"] } else { permission_wants(key.starts_with('p'), kinds) };
                    json!({ "wants": wants, "allowed": allowed })
                }).collect();
                json!({ "site": site, "list": list })
            }).collect();
            sites.sort_by_key(|s| s["site"].as_str().unwrap_or_default().to_string());
            json!(sites)
        }
        "proxies" => json!({"proxies": crate::app::proxy_list(), "bad": []}),
        "stats" => {
            store::save_stats();
            json!({ "blocked": shields::TOTAL_BLOCKED.load(std::sync::atomic::Ordering::Relaxed) })
        }
        "about" => json!({ "version": env!("CARGO_PKG_VERSION") }),
        // Sites and usernames only: a password is sent when the user clicks Show.
        "passwords" => json!({
            "logins": passwords::all().iter().map(|l| json!({ "id": l.id, "origin": l.origin, "username": l.username, "created": l.created, "used": l.used })).collect::<Vec<_>>(),
            "never": passwords::never_list(),
        }),
        _ => Value::Null,
    }
}

/// Commands sent by Onyx's toolbar, its own pages and its menus as `<command> <argument>`.
/// `source` is the page that sent it, for replies.
pub fn command(line: &str, source: Option<Browser>) {
    let (name, arg) = line.split_once(' ').unwrap_or((line, ""));
    let id = arg.split(' ').next().and_then(|a| a.parse::<u32>().ok());
    let active = active_browser();
    let active_id = with(|s| s.active);
    let window = with(|s| s.window.clone());
    match name {
        "ready" => {
            save_prefs(arg);
            if !with(|s| std::mem::replace(&mut s.started, true)) {
                open_startup_tabs();
            }
            static FIRST_READY: std::sync::Once = std::sync::Once::new();
            FIRST_READY.call_once(|| {
                // A new tab puts the cursor in the address bar, which exists only now.
                if with(|s| s.tabs.iter().any(|t| t.id == s.active && is_ui_url(&t.url) && display_url(&t.url).is_empty())) {
                    focus_address_bar();
                }
                offer_migration(false);
            });
        }
        "prefs" => save_prefs(arg),
        // With a link ("new-instance https://…"), the new instance opens it. Web links only: it becomes a program argument.
        "new-instance" => toast(&match crate::app::open_instance(Some(arg).filter(|a| a.starts_with("https://") || a.starts_with("http://"))) {
            Ok(()) if crate::app::proxy_list().is_empty() => "New instance: own logins and cookies, same IP address (add proxies in Settings → Instances)".into(),
            Ok(()) => "New instance opened on its own proxy".into(),
            Err(e) => format!("Couldn't open a new instance: {e}"),
        }),
        "set-proxies" => {
            if let Some(source) = source {
                let bad = crate::app::set_proxy_list(arg);
                reply(&source, "proxies", json!({"proxies": crate::app::proxy_list(), "bad": bad}));
            }
        }
        "set-default" => {
            std::thread::spawn(|| {
                let message = crate::default_browser::make_default().map_or_else(|e| e, String::from);
                client::ui_task(move || toast(&message));
            });
        }
        "new" => new_tab(&new_tab_url(false)),
        "private" => open_tab(&new_tab_url(true), true, None, true),
        "new-right" => {
            let at = with(|s| s.tabs.iter().position(|t| Some(t.id) == id).map(|i| i + 1));
            open_tab(&new_tab_url(false), false, at, true);
        }
        "activate" => id.into_iter().for_each(activate),
        "close" => id.into_iter().for_each(close_tab),
        "close-active" => close_tab(active_id),
        "close-others" | "close-right" => {
            let ids = with(|s| {
                let at = s.tabs.iter().position(|t| Some(t.id) == id).unwrap_or(0);
                s.tabs.iter().enumerate().filter(|(i, t)| {
                    !t.pinned && Some(t.id) != id && (name == "close-others" || *i > at)
                }).map(|(_, t)| t.id).collect()
            });
            close_many(ids);
        }
        "reopen" => {
            if let Some(url) = with(|s| s.closed.pop()) {
                open_tab(&url, false, after_active(), true);
            }
        }
        "duplicate" => {
            let Some(id) = id else { return };
            let (url, private, at) = with(|s| {
                let i = s.tabs.iter().position(|t| t.id == id);
                let t = i.map(|i| &s.tabs[i]);
                (t.map(|t| t.url.clone()).unwrap_or_default(), t.is_some_and(|t| t.private), i.map(|i| i + 1))
            });
            open_tab(&url, private, at, true);
        }
        "pin" => {
            if let Some(id) = id {
                let pinned = with(|s| s.tabs.iter().any(|t| t.id == id && t.pinned));
                set_pinned(id, !pinned);
            }
        }
        "mute-active" => command(&format!("mute {active_id}"), None),
        "mute" => {
            let Some(id) = id else { return };
            let muted = with(|s| s.tabs.iter_mut().find(|t| t.id == id).map(|t| { t.muted = !t.muted; t.muted }));
            if let (Some(muted), Some(host)) = (muted, tab_browser(id).and_then(|b| b.host())) {
                host.set_audio_muted(muted as i32);
            }
            render();
        }
        "move" => {
            let mut parts = arg.split(' ').filter_map(|p| p.parse::<usize>().ok());
            if let (Some(id), Some(index)) = (parts.next(), parts.next()) {
                move_tab(id as u32, index);
            }
        }
        "go" => {
            // Also from a clicked suggestion, which the toolbar doesn't see: its edit is over.
            toolbar_js("onyx.stopEditing && onyx.stopEditing()");
            if let Some(frame) = active.as_ref().and_then(|b| b.main_frame()) {
                frame.load_url(Some(&CefString::from(to_url(arg, &engine()).as_str())));
                frame.browser().and_then(|b| b.host()).inspect(|h| h.set_focus(1));
                with(|s| s.tabs.iter().find(|t| t.id == s.active).map(|t| t.view.clone()))
                    .inspect(|v| v.request_focus());
            }
        }
        "home" => {
            let private = active.as_ref().is_some_and(is_private);
            if let Some(frame) = active.as_ref().and_then(|b| b.main_frame()) {
                frame.load_url(Some(&CefString::from(new_tab_url(private).as_str())));
            }
        }
        "reload-tab" => {
            if let Some(b) = id.and_then(tab_browser) {
                b.reload();
            }
        }
        "back" | "forward" | "reload" | "hard-reload" | "stop" | "devtools" | "print" | "view-source" | "zoom-in"
        | "zoom-out" | "zoom-reset" | "find-next" | "find-prev" | "find-stop" | "find" => {
            let Some(b) = active else { return };
            match name {
                "back" => b.go_back(),
                "forward" => b.go_forward(),
                "reload" => b.reload(),
                "hard-reload" => b.reload_ignore_cache(),
                "stop" => b.stop_load(),
                "print" => b.host().into_iter().for_each(|h| h.print()),
                "view-source" => {
                    let url = b.main_frame().map(|f| client::owned(f.url())).unwrap_or_default();
                    if url.starts_with("http") {
                        open_tab(&format!("view-source:{url}"), is_private(&b), after_active(), true);
                    }
                }
                "zoom-in" => zoom(&b, 1),
                "zoom-out" => zoom(&b, -1),
                "zoom-reset" => zoom(&b, 0),
                "find" => {
                    with(|s| s.find_text = arg.to_string());
                    let host = b.host();
                    match host {
                        Some(h) if !arg.is_empty() => h.find(Some(&CefString::from(arg)), 1, 0, 0),
                        Some(h) => {
                            h.stop_finding(1);
                            find_result(0, 0);
                        }
                        None => {}
                    }
                }
                "find-next" | "find-prev" => {
                    let text = with(|s| s.find_text.clone());
                    if let (Some(h), false) = (b.host(), text.is_empty()) {
                        h.find(Some(&CefString::from(text.as_str())), (name == "find-next") as i32, 0, 1);
                    }
                }
                "find-stop" => b.host().into_iter().for_each(|h| h.stop_finding(1)),
                _ => show_dev_tools(&b, None),
            }
        }
        "fullscreen" => set_fullscreen(!with(|s| s.fullscreen)),
        "min" | "max" | "closewin" => {
            let Some(w) = window else { return };
            match name {
                "min" => w.minimize(),
                "closewin" => w.close(),
                _ if w.is_maximized() != 0 => w.restore(),
                _ => w.maximize(),
            }
        }
        "allow" => {
            // From the fake-site warning: "Continue anyway". arg is the full URL.
            if let (Some(host), Some(frame)) = (shields::host_of(arg), active.as_ref().and_then(|b| b.main_frame())) {
                with(|s| s.allowed_hosts.push(shields::registrable_domain(&host)));
                frame.load_url(Some(&CefString::from(arg)));
            }
        }
        // Menus: "<menu> <x> <y> [what it is about]", the point in the sending page's coordinates.
        "menu" | "tabmenu" | "shieldmenu" | "bookmarkmenu" | "sitemenu" => {
            let mut parts = arg.splitn(3, ' ');
            let (x, y) = (parts.next().and_then(|n| n.parse().ok()), parts.next().and_then(|n| n.parse().ok()));
            let about = parts.next().unwrap_or_default();
            let point = source.as_ref().zip(x.zip(y)).and_then(|(b, (x, y))| point_in_window(b, x, y));
            if let Some(point) = point {
                menus::show(name, point, about, active_id);
            }
        }
        "menu-run" => {
            hide_menu_keeping_context();
            if let Ok(index) = arg.parse::<usize>() {
                menus::run(index);
            }
        }
        "menu-close" => hide_menu(),
        // The Shields panel grows and shrinks with its content.
        "menu-size" => {
            if let (Ok(height), Some(menu), Some(window)) = (arg.parse::<i32>(), with(|s| s.menu.clone()), with(|s| s.window.clone())) {
                let mut bounds = menu.bounds();
                bounds.height = height.clamp(60, (window.bounds().height - bounds.y - 4).max(60));
                menu.set_bounds(Some(&bounds));
                if menu.is_visible() == 0 && with(|s| s.menu_open.is_some()) {
                    menu.set_visible(1);
                    if let Some(view) = with(|s| s.menu_view.clone()) {
                        view.request_focus();
                    }
                }
            }
        }
        "scripts-toggle" | "cookies-toggle" => {
            let Some(browser) = active.filter(|b| !is_private(b)) else { return };
            let url = browser.main_frame().map(|f| client::owned(f.url())).unwrap_or_default();
            if shields::host_of(&url).is_none() {
                return;
            }
            let kind = if name == "scripts-toggle" { ContentSettingTypes::JAVASCRIPT } else { ContentSettingTypes::COOKIES };
            let blocked = if name == "scripts-toggle" { !scripts_blocked(&browser, &url) } else { !cookies_blocked(&browser, &url) };
            let Some(host) = shields::host_of(&url) else { return };
            let site = shields::registrable_domain(&host);
            if let Some(context) = browser.host().and_then(|h| h.request_context()) {
                let value = if blocked { ContentSettingValues::BLOCK } else { ContentSettingValues::DEFAULT };
                // Chromium keeps this per address: cover the page, the site, and its www. form.
                for target in [url.clone(), format!("https://{site}/"), format!("https://www.{site}/"), format!("http://{site}/"), format!("http://www.{site}/")] {
                    let u = CefString::from(target.as_str());
                    context.set_content_setting(Some(&u), Some(&u), kind, value);
                }
            }
            browser.reload();
        }
        "site-clear" => {
            // Private tabs keep nothing to clear (and this would clear the normal profile's data).
            if active.as_ref().is_some_and(is_private) {
                return;
            }
            if let Some(site) = active.as_ref().and_then(|b| b.main_frame()).and_then(|f| shields::host_of(&client::owned(f.url()))) {
                let site = shields::registrable_domain(&site);
                clear_site(&site);
                toast(&format!("Cookies and site data for {site} cleared"));
            }
        }
        "dialog-close" => hide_dialog(),
        "popup-allow" => answer_popup(true, arg == "1"),
        "popup-block" => answer_popup(false, arg == "1"),
        "set-drm" => {
            crate::app::set_drm(arg == "1");
            toast(if arg == "1" { "Protected video turns on when you restart Onyx (twice the first time)" } else { "Protected video turns off when you restart Onyx" });
        }
        "set-extensions" => {
            if let Some(source) = source {
                let bad = crate::app::set_extension_list(arg);
                reply(&source, "extensions", json!({ "folders": crate::app::extension_list(), "bad": bad, "saved": true }));
            }
        }
        "breach-check" => check_breaches(),
        "screenshot" => screenshot(),
        "container" => open_container(&new_tab_url(true), None),
        // Pick one of the proxies saved in Settings → Instances for a new container tab.
        "container-proxy" => {
            let lines = crate::app::proxy_list();
            // shortcut: proxies that need a login only work for instances (they go through the login relay).
            let items: Vec<Value> = lines.iter().filter(|l| !l.contains('@')).map(|l| json!({ "title": l, "url": "New container tab through this proxy", "cmd": format!("container-via {l}") })).collect();
            if items.is_empty() {
                toast(if lines.is_empty() { "Add proxies first: Settings → Instances" } else { "Proxies with a login only work for instances" });
            } else {
                show_dialog(560, 460, &format!("onyxDialog.pick({})", json!({ "hint": "Open a container tab through which proxy?", "items": items })));
            }
        }
        "container-via" => {
            if crate::app::proxy_list().iter().any(|l| l == arg && !l.contains('@')) {
                open_container(&new_tab_url(true), Some(arg));
            }
        }
        "sleep" => id.into_iter().for_each(sleep_tab),
        "sleep-active" => sleep_tab(active_id),
        "group-new" => {
            if let Some(id) = id {
                let name = with(|s| new_group_name(s));
                set_group(id, &name);
            }
        }
        // "<tab> <group>": into that group; "<tab>": out of its group.
        "group-add" | "group-remove" => {
            if let Some(id) = id {
                set_group(id, arg.split_once(' ').map_or("", |(_, group)| group));
            }
        }
        "group-rename-ask" => {
            if let Some(id) = id {
                show_dialog(560, 200, &format!("onyxDialog.pick({})", json!({ "hint": "New name for the group, then Enter", "items": [], "free": format!("group-rename {id} ") })));
            }
        }
        // "<tab> <name>": every tab of that tab's group gets the new name.
        "group-rename" => {
            let name: String = arg.split_once(' ').map_or("", |(_, n)| n).trim().chars().filter(|c| !c.is_control()).take(24).collect();
            with(|s| {
                let Some(old) = s.tabs.iter().find(|t| Some(t.id) == id).map(|t| t.group.clone()).filter(|g| !g.is_empty() && !name.is_empty()) else { return };
                s.tabs.iter_mut().filter(|t| t.group == old).for_each(|t| t.group = name.clone());
                s.collapsed.iter_mut().filter(|c| **c == old).for_each(|c| *c = name.clone());
            });
            render();
        }
        // Collapse or expand the group of this tab.
        "group-toggle" => {
            with(|s| {
                let Some(group) = s.tabs.iter().find(|t| Some(t.id) == id).map(|t| t.group.clone()).filter(|g| !g.is_empty()) else { return };
                match s.collapsed.iter().position(|c| *c == group) {
                    Some(i) => drop(s.collapsed.remove(i)),
                    None => s.collapsed.push(group),
                }
            });
            render();
        }
        "group-close" => {
            let ids = with(|s| {
                let group = s.tabs.iter().find(|t| Some(t.id) == id).map(|t| t.group.clone()).unwrap_or_default();
                s.tabs.iter().filter(|t| !group.is_empty() && t.group == group).map(|t| t.id).collect::<Vec<_>>()
            });
            close_many(ids);
        }
        // The loaded extensions' own pages (popup, options), opened as tabs.
        "extensions" => {
            let items: Vec<Value> = crate::app::extension_pages().into_iter().map(|(title, url)| json!({ "title": title, "url": url, "cmd": format!("ext-open {url}") })).collect();
            if items.is_empty() {
                toast("No extension with a popup or options page is loaded (Settings → Extensions)");
            } else {
                show_dialog(560, 460, &format!("onyxDialog.pick({})", json!({ "hint": "Open an extension's page", "items": items })));
            }
        }
        "ext-open" => {
            if crate::app::extension_pages().iter().any(|(_, url)| url == arg) {
                open_tab(arg, false, after_active(), true);
            }
        }
        "palette" => show_dialog(560, 460, &format!("onyxDialog.pick({})", json!({ "hint": "Type a command", "items": palette() }))),
        "find-all-ask" => show_dialog(560, 460, &format!("onyxDialog.pick({})", json!({ "hint": "Find in all tabs: type the words, then Enter", "items": [], "free": "find-all " }))),
        "find-all" => find_all(arg),
        // "<tab> <text>": go to that tab and show the matches there.
        "find-in-tab" => {
            let text = arg.split_once(' ').map_or("", |(_, t)| t);
            if let Some(id) = id {
                activate(id);
                // The find bar opens with the words in it, and searches.
                toolbar_js(&format!("document.getElementById('findText').value = {}; onyx.openFind()", json!(text)));
            }
        }
        "panic" => panic_close(),
        "translate" => {
            let url = active.as_ref().and_then(|b| b.main_frame()).map(|f| client::owned(f.url())).unwrap_or_default();
            if url.starts_with("http") {
                let to = with(|s| s.translate_to.clone());
                let address = format!("https://translate.google.com/translate?sl=auto&tl={}&u={}", if to.is_empty() { "en" } else { &to }, encode(&url, ""));
                command(&format!("go-url {address}"), None);
            } else {
                toast("Only web pages can be translated");
            }
        }
        "set-rules" => {
            crate::app::save_user_rules(arg);
            if let Some(source) = source {
                reply(&source, "rules", json!({ "sites": shields::user_rules(), "saved": true }));
            }
        }
        // From the activity feed: block everything this page fetches from that site, from now on.
        "block-host" => {
            let mut sites = shields::user_rules();
            sites.push(arg.to_string());
            crate::app::save_user_rules(&sites.join("\n"));
            match shields::user_rules().iter().any(|s| arg.trim_start_matches("www.") == s) {
                true => toast(&format!("{arg} is blocked from now on (Settings → Shields → My blocked sites)")),
                false => toast("That address can't be blocked"),
            }
        }
        "set-instance-names" => {
            crate::app::set_instance_names(arg);
            toast("Names saved. Instances show them when they next open");
        }
        "search-tabs" => {
            let tabs: Vec<Value> = with(|s| s.tabs.iter().map(|t| json!({ "id": t.id, "title": t.title, "url": t.url, "private": t.private })).collect());
            show_dialog(560, 460, &format!("onyxDialog.tabs({})", json!(tabs)));
        }
        "reader" => {
            if let Some(frame) = active.as_ref().and_then(|b| b.main_frame()).filter(|f| CefString::from(&f.url()).to_string().starts_with("http")) {
                frame.execute_java_script(Some(&CefString::from(include_str!("reader.js"))), Some(&CefString::from("")), 0);
            }
        }
        "panel-page" => {
            let url = active.as_ref().and_then(|b| b.main_frame()).map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
            if url.starts_with("http") {
                toggle_panel(&url);
            }
        }
        "test-proxies" => {
            // Can each proxy be reached, and how fast does it answer? Off the UI thread: a dead one takes seconds.
            let proxies = crate::app::proxy_list();
            std::thread::spawn(move || {
                let results: Vec<Value> = proxies.iter().map(|line| match test_proxy(line) {
                    Ok(ms) => json!({ "proxy": line, "ok": true, "ms": ms }),
                    Err(e) => json!({ "proxy": line, "ok": false, "error": e }),
                }).collect();
                client::ui_task(move || settings_js("proxy-test", json!(results)));
            });
        }
        "permission-allow" => answer_permission(true),
        "permission-block" => answer_permission(false),
        "permission-forget" => {
            let mut saved = store::load::<Permissions>(PERMISSIONS_FILE).unwrap_or_default();
            saved.remove(arg);
            // Chromium keeps its own copy of each answer: reset those too, or the site is never asked again.
            if let Some(context) = request_context_get_global_context() {
                use ContentSettingTypes as T;
                let url = CefString::from(arg);
                // Only plain allow/block settings: Chromium aborts on the ones that hold more than that.
                for kind in [T::NOTIFICATIONS, T::GEOLOCATION, T::MEDIASTREAM_MIC, T::MEDIASTREAM_CAMERA, T::CLIPBOARD_READ_WRITE,
                    T::MIDI_SYSEX, T::AUTOMATIC_DOWNLOADS]
                {
                    context.set_content_setting(Some(&url), Some(&url), kind, ContentSettingValues::DEFAULT);
                }
            }
            store::save(PERMISSIONS_FILE, &saved);
            store::flush();
            if let Some(source) = source {
                reply(&source, "permissions", page_data("permissions", ""));
            }
        }
        "dialog-ready" => {
            let code = with(|s| s.dialog_code.clone());
            if !code.is_empty() {
                dialog_js(&code);
            }
        }
        "pw-save" | "pw-never" | "pw-dismiss" | "login-fill" | "login-generate" | "password-reveal" | "password-delete" | "password-never-remove" => {
            password_command(name, arg, source.as_ref())
        }
        "close-all" => {
            hide_dialog();
            with(|s| s.close_confirmed = true);
            if let Some(window) = window.clone() {
                window.close();
            }
        }
        // Live address-bar suggestions: the toolbar sends the typed query, we fetch from the engine.
        "suggest" => fetch_suggestions(arg),
        // The toolbar renders the dropdown: {x,y,w} = field bottom-left + width (toolbar coords),
        // rows = what to draw, sel = highlighted row. We place it under the field, keeping focus.
        "suggest-show" => {
            if let Ok(v) = serde_json::from_str::<Value>(arg) {
                let i = |k: &str, d: i64| v[k].as_i64().unwrap_or(d) as i32;
                let rows = &v["rows"];
                let count = rows.as_array().map_or(0, Vec::len);
                if let Some(point) = source.as_ref().and_then(|b| point_in_window(b, i("x", 0), i("y", 0))) {
                    show_suggest(point, i("w", 320), rows, count, i("sel", -1));
                }
            }
        }
        "suggest-hide" => hide_suggest(),
        "migrate-show" => offer_migration(true),
        "google-import" => import_from_google(),
        // The toolbar found a newer release (onyx.js latestRelease); arg is {version, url} JSON.
        "update-prompt" => show_dialog(430, 300, &format!("onyxDialog.update({arg})")),
        // "<version> <size> <url>": download the installer in the background to apply on next exit.
        "update-download" => {
            let mut parts = arg.splitn(3, ' ');
            if let (Some(version), Some(size), Some(url)) = (parts.next(), parts.next(), parts.next()) {
                download_update(version, size.parse().unwrap_or(0), url);
            }
        }
        "migrate-yes" => run_migration(arg.to_string()),
        "migrate-no" => {
            store::save("migrated.json", &true);
            hide_dialog();
        }
        "panel" => toggle_panel(arg),
        "tab" | "tab-private" => {
            // From Onyx's pages: open a web address in a new tab.
            if arg.starts_with("https://") || arg.starts_with("http://") {
                open_tab(arg, name == "tab-private", after_active(), true);
            }
        }
        "go-url" => {
            if arg.starts_with("https://") || arg.starts_with("http://") {
                command(&format!("go {arg}"), None);
            }
        }
        "bookmark-remove" => toolbar_js(&format!("onyx.removeBookmark({})", json!(arg))),
        "sidebar-remove" => sidebar_js(&format!("onyxSidebar.remove({})", json!(arg))),
        "icons-clear" => store::clear_icons(),
        // Settings live in the pages' storage: the toolbar flips one and sends "prefs" back.
        "pref-toggle" => toolbar_js(&format!("onyx.togglePref({})", json!(arg))),
        "open" => open_page(arg),
        "bookmark" => toolbar_js("onyx.toggleBookmark()"),
        "find-open" => {
            // Keys must go to the toolbar's find field, not the page.
            if let Some(toolbar) = with(|s| s.toolbar.clone()) {
                toolbar.request_focus();
            }
            toolbar_js("onyx.openFind()");
        }
        "shields-toggle" => {
            let site = active
                .as_ref()
                .and_then(|b| b.main_frame())
                .and_then(|f| shields::host_of(&client::owned(f.url())))
                .map(|h| shields::registrable_domain(&h));
            if let Some(site) = site {
                // The toolbar keeps the preferences: it flips the site, sends "prefs", then reloads.
                toolbar_js(&format!("onyx.toggleSite({})", json!(site)));
            }
        }
        "hosts" => {
            let sites: Vec<String> = store::top_sites(400).into_iter().map(|(site, _, _)| site).collect();
            toolbar_js(&format!("onyx.hosts({})", json!(sites)));
        }
        "data" => {
            if let Some(source) = source {
                let (kind, rest) = arg.split_once(' ').unwrap_or((arg, ""));
                reply(&source, kind, page_data(kind, rest));
                if kind == "icons" {
                    crate::client::fetch_icons(&source, rest);
                }
            }
        }
        "history-delete" => store::delete_visits(arg),
        "history-clear" => store::clear_history(),
        "stats-reset" => {
            shields::TOTAL_BLOCKED.store(0, std::sync::atomic::Ordering::Relaxed);
            store::save_stats();
        }
        "clear-site-data" => {
            if let Some(cookies) = cookie_manager_get_global_manager(None) {
                cookies.delete_cookies(None, None, None);
            }
            // Cache too, through the DevTools protocol of any open tab.
            if let Some(host) = active.and_then(|b| b.host()) {
                host.execute_dev_tools_method(0, Some(&CefString::from("Network.clearBrowserCache")), None);
            }
            toast("Cookies and cache cleared");
        }
        "show-download" => {
            let path = with(|s| s.downloads.iter().find(|d| Some(d.id) == id).map(|d| d.path.clone()));
            path.inspect(|p| show_in_folder(p));
        }
        _ => eprintln!("Onyx: unknown command {line}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_urls_are_only_web_pages_and_files() {
        let dir = std::env::temp_dir().join(format!("onyx-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("my notes #1.txt"), "x").unwrap();
        assert_eq!(launch_url("https://example.com/a?b#c", &dir).as_deref(), Some("https://example.com/a?b#c"));
        assert_eq!(launch_url("HTTP://example.com", &dir).as_deref(), Some("HTTP://example.com"));
        let file = launch_url("my notes #1.txt", &dir).unwrap();
        assert!(file.starts_with("file:///") && file.ends_with("/my%20notes%20%231.txt"), "{file}");
        for bad in ["javascript:alert(1)", "data:text/html,x", "chrome://settings", "missing.txt", "--remote-debugging-port=1"] {
            assert_eq!(launch_url(bad, &dir), None, "{bad}");
        }
        assert_eq!(launch_url(&ui_url("settings.html"), &dir), None);
        for sneaky in [ui_url("settings.html").replacen("file://", "FILE://", 1), ui_url("settings.html").replacen("file://", "file://localhost", 1), ui_url("settings.html").replace("/ui/", "/./ui/")] {
            assert_eq!(launch_url(&sneaky, &dir), None, "{sneaky}");
        }
        assert_eq!(launch_url(&format!("file://{}/my%20notes%20%231.txt", dir.display()), &dir), Some(file.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn typed_text_is_an_address_or_a_search() {
        let go = |t: &str| to_url(t, "ddg");
        for (typed, url) in [
            ("example.com", "https://example.com"),
            ("Sub.Example.co.uk/a?b=1#c", "https://Sub.Example.co.uk/a?b=1#c"),
            ("example.com:8443/x", "https://example.com:8443/x"),
            ("localhost:8000", "http://localhost:8000"),
            ("127.0.0.1:8000/a.html", "http://127.0.0.1:8000/a.html"),
            ("https://example.com/a b", "https://example.com/a b"),
        ] {
            assert_eq!(go(typed), url);
        }
        for typed in ["cats", "what is rust", "3.5", "1.5 cups", "e.g.", "a@b.com", "what...why", ".net", "c++", "example.com is down", "foo:bar.com", "v1.2.3"] {
            assert!(go(typed).starts_with("https://duckduckgo.com/?q="), "{typed} -> {}", go(typed));
        }
    }

    #[test]
    fn compares_update_versions() {
        assert!(newer_version("1.0.9", "1.0.8"));
        assert!(newer_version("1.1.0", "1.0.9"));
        assert!(!newer_version("1.0.8", "1.0.8"));
        assert!(!newer_version("1.0.7", "1.0.8"));
        assert!(!newer_version("", "1.0.8"));
    }

    #[test]
    fn cookies_of_a_site_and_its_subdomains() {
        assert!(cookie_of_site(".example.com", "example.com") && cookie_of_site("mail.Example.com", "example.com"));
        assert!(!cookie_of_site("notexample.com", "example.com") && !cookie_of_site("example.com.evil.net", "example.com"));
    }

    #[test]
    fn recognizes_onyx_pages_as_chromium_writes_them() {
        let win = "C:/Users/John's PC (2)/AppData/Local/Programs/Onyx/ui";
        // Our own encoding and Chromium's (which keeps ' and ( ) and may change the drive letter's case).
        for url in [
            ui_url_for(win, "toolbar.html"),
            "file:///C:/Users/John's%20PC%20(2)/AppData/Local/Programs/Onyx/ui/toolbar.html".into(),
        ] {
            assert_eq!(page_in_dir(&url, win), Some("toolbar.html"), "{url}");
        }
        if !cfg!(target_os = "linux") {
            let lower = "file:///c:/users/john's%20pc%20(2)/appdata/local/programs/onyx/ui/settings.html#passwords";
            assert_eq!(page_in_dir(lower, win), Some("settings.html#passwords"));
        }
        let mac = "/Applications/Onyx.app/Contents/Resources/ui";
        assert_eq!(page_in_dir("file:///Applications/Onyx.app/Contents/Resources/ui/newtab.html?private", mac), Some("newtab.html?private"));
        // Not Onyx's: other folders, look-alike folder names, climbing out, web pages.
        for url in [
            "file:///C:/Users/John's%20PC%20(2)/Downloads/toolbar.html",
            "file:///C:/Users/John's%20PC%20(2)/AppData/Local/Programs/Onyx/uifake/toolbar.html",
            "file:///C:/Users/John's%20PC%20(2)/AppData/Local/Programs/Onyx/ui/../evil.html",
            "file:///C:/Users/John's%20PC%20(2)/AppData/Local/Programs/Onyx/ui/%2E%2E/evil.html",
            "https://example.com/C:/Users/John's%20PC%20(2)/AppData/Local/Programs/Onyx/ui/toolbar.html",
        ] {
            assert_eq!(page_in_dir(url, win), None, "{url}");
        }
        assert!(is_ui_url(&ui_url("toolbar.html")));
        assert_eq!(display_url(&ui_url("settings.html")), "onyx://settings");
    }

    fn ui_url_for(dir: &str, page: &str) -> String {
        format!("file:///{}", encode(&format!("{dir}/{page}"), "/:"))
    }

    #[test]
    fn address_bar_input() {
        let ddg = |u: &str| to_url(u, "ddg");
        assert_eq!(ddg("example.com"), "https://example.com");
        assert_eq!(ddg("example.com/a b"), "https://duckduckgo.com/?q=example.com%2Fa%20b&kae=d");
        assert_eq!(ddg("https://x.org/path"), "https://x.org/path");
        assert_eq!(ddg("localhost:3000"), "http://localhost:3000");
        assert_eq!(ddg("192.168.1.1"), "http://192.168.1.1");
        assert_eq!(ddg("how to cook rice"), "https://duckduckgo.com/?q=how%20to%20cook%20rice&kae=d");
        assert_eq!(ddg("rust"), "https://duckduckgo.com/?q=rust&kae=d");
        assert_eq!(ddg("c++ & rust?"), "https://duckduckgo.com/?q=c%2B%2B%20%26%20rust%3F&kae=d");
        assert_eq!(ddg("  wikipedia.org  "), "https://wikipedia.org");
        assert_eq!(to_url("rust", "brave"), "https://search.brave.com/search?q=rust");
        assert_eq!(to_url("rust", "startpage"), "https://www.startpage.com/do/search?q=rust");
    }

    #[test]
    fn strong_passwords_are_long_and_differ() {
        let (a, b) = (strong_password().unwrap(), strong_password().unwrap());
        assert_eq!(a.chars().count(), 20);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_graphic()));
    }

    #[test]
    fn only_the_update_key_signs_updates() {
        // Made with the real key: openssl pkeyutl -sign -rawin over this digest.
        let digest = b"cd7400a53c960992234b16cf346c0ca7f8518c2195ea3d41ace03804ae5c990a";
        let signature = "EYf52iFFicldCoMGswAaDmmDIhu9YBgjUD/GxqH38ima39+4/2Pgn9LbkjJGqqqF0U8nqmWbpduO18rN+0qbAg==";
        assert!(signed_by_update_key(digest, signature));
        assert!(signed_by_update_key(digest, &format!("{signature}\n")));
        assert!(!signed_by_update_key(b"cd7400a53c960992234b16cf346c0ca7f8518c2195ea3d41ace03804ae5c990b", signature));
        assert!(!signed_by_update_key(digest, ""));
        assert!(!signed_by_update_key(digest, "not base64!"));
        let file = std::env::temp_dir().join(format!("onyx-sig-test-{}", std::process::id()));
        std::fs::write(&file, "onyx update signature test").unwrap();
        assert!(update_is_signed(&file, signature));
        std::fs::write(&file, "onyx update signature test.").unwrap();
        assert!(!update_is_signed(&file, signature));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn leaked_passwords_are_matched_by_hash_ending() {
        let answer = "0018A45C4D1DEF81644B54AB7F969B88D65:1\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:9545824\r\nABCDEF0123456789ABCDEF0123456789ABC:0\r\n";
        let counts = leak_counts(answer, ["1e4c9b93f3f0682250b6cf8331b7ee68fd8", "ABCDEF0123456789ABCDEF0123456789ABC", "FFFF"].into_iter());
        assert_eq!(counts, vec![9545824, 0, 0]);
    }

    #[test]
    fn onyx_pages() {
        let settings = to_url("onyx://settings", "ddg");
        assert!(is_ui_url(&settings) && settings.ends_with("/settings.html"));
        assert_eq!(display_url(&settings), "onyx://settings");
        let history = to_url("onyx://history/", "ddg");
        assert_eq!(display_url(&history), "onyx://history");
        assert_eq!(display_url(&new_tab_url(true)), "");
        assert_eq!(display_url("https://a.com/"), "https://a.com/");
    }

    #[test]
    fn encoding_keeps_only_safe_characters() {
        assert_eq!(encode("C:/Users/Jöhn Smith/ui", "/:"), "C:/Users/J%C3%B6hn%20Smith/ui");
    }
}
