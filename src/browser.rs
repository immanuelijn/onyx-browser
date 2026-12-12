//! The Onyx window: toolbar on top, one page view per tab below. All functions run on the UI thread.

use crate::{app, client, menus, renderer, shields, store};
use cef::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;

const TOOLBAR_HEIGHT: i32 = 84;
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
    /// Private tabs share an in-memory session that is thrown away when the last one closes.
    pub private: bool,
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
    search: String,
    startup: String,
    private_context: Option<RequestContext>,
    find_text: String,
    pub fullscreen: bool,
    saved_session: Option<(Vec<(String, bool)>, usize)>,
}

impl State {
    pub fn search_engine(&self) -> String {
        self.search.clone()
    }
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

pub fn is_ui_url(url: &str) -> bool {
    url.starts_with(&ui_url(""))
}

pub fn new_tab_url(private: bool) -> String {
    ui_url("newtab.html") + if private { "?private" } else { "" }
}

/// Onyx's pages as the address bar shows them: onyx://settings, onyx://history... The new tab page shows nothing.
pub fn display_url(url: &str) -> String {
    let Some(page) = url.strip_prefix(&ui_url("")) else { return url.to_string() };
    let (file, hash) = page.split_once('#').unwrap_or((page, ""));
    match file.split('?').next().unwrap_or_default() {
        "library.html" if !hash.is_empty() => format!("onyx://{hash}"),
        "settings.html" => "onyx://settings".into(),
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

/// Turns address-bar input into a URL: an Onyx page, a web address, or a search.
pub fn to_url(input: &str, engine: &str) -> String {
    let text = input.trim();
    if let Some(page) = text.strip_prefix("onyx://") {
        let page = page.trim_end_matches('/');
        return match page {
            "history" | "bookmarks" | "downloads" => format!("{}#{page}", ui_url("library.html")),
            "settings" => ui_url("settings.html"),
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
    let host_name = host.split(':').next().unwrap_or_default();
    let looks_like_address = !text.contains(' ')
        && (host_name == "localhost"
            || host_name.parse::<std::net::Ipv4Addr>().is_ok()
            || (host_name.contains('.') && !host_name.starts_with('.') && !host_name.ends_with('.')));
    if looks_like_address {
        let local = host_name == "localhost" || host_name.parse::<std::net::Ipv4Addr>().is_ok();
        return format!("{}://{text}", if local { "http" } else { "https" });
    }
    search_url(engine, text)
}

fn engine() -> String {
    with(|s| s.search.clone())
}

// ---------- Window ----------

pub fn open_window() {
    let mut toolbar_client = client::OnyxClient::new(client::Kind::Toolbar);
    let settings = BrowserSettings { background_color: 0xFF000000, ..Default::default() };
    let toolbar = browser_view_create(
        Some(&mut toolbar_client),
        Some(&CefString::from(ui_url("toolbar.html").as_str())),
        Some(&settings),
        None,
        None,
        Some(&mut client::OnyxBrowserViewDelegate::new(false)),
    );
    with(|s| s.toolbar = toolbar);
    window_create_top_level(Some(&mut client::MainWindowDelegate::new()));
}

/// Called once the main window exists: lay out toolbar + tab area. Tabs open once the toolbar
/// has sent the user's preferences (see "ready").
pub fn build_window(window: &Window) {
    window.set_title(Some(&CefString::from("Onyx")));
    if let (Ok(png), Some(mut icon)) = (std::fs::read(app::ui_dir().join("icon.png")), image_create()) {
        icon.add_png(1.0, Some(&png));
        window.set_window_app_icon(Some(&mut icon));
        window.set_window_icon(Some(&mut icon));
    }
    let layout = window.set_to_box_layout(Some(&BoxLayoutSettings { horizontal: 0, cross_axis_alignment: AxisAlignment::STRETCH, ..Default::default() }));

    let toolbar_panel = panel_create(Some(&mut client::FixedHeightPanel::new(TOOLBAR_HEIGHT)));
    let content = panel_create(None);
    let (Some(toolbar_panel), Some(content), Some(layout)) = (toolbar_panel, content, layout) else { return };
    toolbar_panel.set_to_fill_layout();
    if let Some(toolbar) = with(|s| s.toolbar.clone()) {
        toolbar_panel.add_child_view(Some(&mut View::from(&toolbar)));
    }
    content.set_to_fill_layout();
    window.add_child_view(Some(&mut View::from(&toolbar_panel)));
    window.add_child_view(Some(&mut View::from(&content)));
    layout.set_flex_for_view(Some(&mut View::from(&content)), 1);

    with(|s| {
        s.window = Some(window.clone());
        s.content = Some(content);
        s.toolbar_panel = Some(toolbar_panel);
    });
    window.show();
}

/// First tabs: the last session, or a new tab page.
fn open_startup_tabs() {
    let session: Option<Session> = if with(|s| s.startup == "restore") { store::load("session.json") } else { None };
    match session.filter(|s| !s.tabs.is_empty()) {
        Some(session) => {
            for (url, pinned) in &session.tabs {
                let url = if url.is_empty() { new_tab_url(false) } else { to_url(url, &engine()) };
                open_tab(&url, false, None, false);
                if *pinned {
                    with(|s| s.tabs.last_mut().map(|t| t.pinned = true));
                }
            }
            let active = with(|s| s.tabs.get(session.active).or(s.tabs.first()).map(|t| t.id));
            active.into_iter().for_each(activate);
        }
        None => new_tab(&new_tab_url(false)),
    }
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
    let mut tab_client = client::OnyxClient::new(client::Kind::Content);
    let mut context = if private { private_context() } else { None };
    let view = browser_view_create(
        Some(&mut tab_client),
        Some(&CefString::from(url)),
        Some(&BrowserSettings::default()),
        renderer_extra_info().as_mut(),
        context.as_mut(),
        Some(&mut client::OnyxBrowserViewDelegate::new(false)),
    );
    if let Some(view) = view {
        add_tab_view(view, url, private, position, focus);
    }
}

pub fn add_tab_view(view: BrowserView, url: &str, private: bool, position: Option<usize>, focus: bool) {
    let (content, id) = with(|s| {
        s.next_id += 1;
        let id = s.next_id;
        let tab = Tab {
            id,
            view: view.clone(),
            title: if private { "Private Tab" } else { "New Tab" }.into(),
            url: url.into(),
            favicon: String::new(),
            loading: true,
            pinned: false,
            muted: false,
            private,
        };
        let at = position.unwrap_or(s.tabs.len()).min(s.tabs.len());
        s.tabs.insert(at, tab);
        (s.content.clone(), id)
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
    let tabs: Vec<(u32, BrowserView, bool)> = with(|s| {
        s.active = id;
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
    if let Some(content) = content {
        content.remove_child_view(Some(&mut View::from(&removed.view)));
    }
    match next {
        Some(next) if !closing => {
            if with(|s| s.active == id) { activate(next) } else { render() }
        }
        Some(_) => {}
        None => {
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
        s.tabs.iter().map(|t| t.view.clone()).collect()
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

fn zoom_percent(browser: &Browser) -> f64 {
    let level = browser.host().map(|h| h.zoom_level()).unwrap_or(0.0);
    (1.2f64.powf(level) * 100.0).round()
}

/// Sends the full tab list to the toolbar page, and keeps the session file up to date.
pub fn render() {
    let (tabs, active_id, maximized, session) = with(|s| {
        let tabs: Vec<_> = s
            .tabs
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "url": display_url(&t.url),
                    "favicon": t.favicon,
                    "loading": t.loading,
                    "pinned": t.pinned,
                    "muted": t.muted,
                    "private": t.private,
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
    });
    toolbar_js(&format!("onyx.render({state})"));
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
    let (window, panel) = with(|s| {
        s.fullscreen = on;
        (s.window.clone(), s.toolbar_panel.clone())
    });
    if let Some(panel) = panel {
        panel.set_visible((!on) as i32);
    }
    if let Some(window) = window {
        window.set_fullscreen(on as i32);
        window.layout();
    }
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

/// The user's preferences, sent by the toolbar at start and whenever they change.
fn apply_prefs(json: &str) {
    let Ok(prefs) = serde_json::from_str::<Value>(json) else { return };
    let flag = |key: &str| prefs[key].as_bool().unwrap_or(true);
    let config = shields::Config {
        off: prefs["off"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect(),
        gpc: flag("gpc"),
        strip: flag("strip"),
        youtube: flag("youtube"),
    };
    let changed = config != shields::config();
    shields::set_config(config);
    with(|s| {
        s.search = prefs["search"].as_str().unwrap_or("ddg").into();
        s.startup = prefs["startup"].as_str().unwrap_or("newtab").into();
    });
    if changed {
        send_renderer_config();
    }
    render();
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
    #[cfg(not(target_os = "windows"))]
    let result = std::process::Command::new("xdg-open")
        .arg(std::path::Path::new(path).parent().unwrap_or(std::path::Path::new("/")))
        .spawn();
    if let Err(e) = result {
        eprintln!("Onyx: could not open the folder: {e}");
    }
}

/// Data for Onyx's own pages (library, settings, new tab).
fn page_data(kind: &str) -> Value {
    match kind {
        "history" => json!(store::history().iter().rev().map(|v| json!({"url": v.url, "title": v.title, "time": v.time})).collect::<Vec<_>>()),
        "topsites" => json!(store::top_sites(8).into_iter().map(|(site, title, _)| json!({"url": format!("https://{site}/"), "site": site, "title": title})).collect::<Vec<_>>()),
        "downloads" => with(|s| {
            json!(s.downloads.iter().rev().map(|d| json!({
                "id": d.id, "name": d.name, "path": d.path, "url": d.url, "received": d.received,
                "total": d.total, "done": d.done, "canceled": d.canceled, "time": d.time,
            })).collect::<Vec<_>>())
        }),
        "stats" => {
            store::save_stats();
            json!({ "blocked": shields::TOTAL_BLOCKED.load(std::sync::atomic::Ordering::Relaxed) })
        }
        "about" => json!({ "version": env!("CARGO_PKG_VERSION") }),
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
            apply_prefs(arg);
            if !with(|s| std::mem::replace(&mut s.started, true)) {
                open_startup_tabs();
            }
        }
        "prefs" => apply_prefs(arg),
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
        // Menus: "<menu> <x> <y> [tab id]", the point in toolbar coordinates.
        "menu" | "tabmenu" | "shieldmenu" => {
            let nums: Vec<i32> = arg.split(' ').filter_map(|n| n.parse().ok()).collect();
            if let [x, y, rest @ ..] = nums.as_slice() {
                menus::show(name, *x, *y, rest.first().map(|id| *id as u32).unwrap_or(active_id));
            }
        }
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
                reply(&source, arg, page_data(arg));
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
