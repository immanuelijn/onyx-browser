//! The TP window: toolbar on top, one page view per tab below. All functions run on the UI thread.

use crate::{app, client};
use cef::*;
use serde_json::json;
use std::cell::RefCell;

const TOOLBAR_HEIGHT: i32 = 84;

pub struct Tab {
    pub id: u32,
    pub view: BrowserView,
    pub title: String,
    pub url: String,
    pub favicon: String,
    pub loading: bool,
}

#[derive(Default)]
pub struct State {
    pub window: Option<Window>,
    pub toolbar: Option<BrowserView>,
    pub content: Option<Panel>,
    pub tabs: Vec<Tab>,
    pub active: u32,
    next_id: u32,
    /// Set by on_before_popup: the next popup is a real window (e.g. a login popup), not a tab.
    pub popup_as_window: bool,
    /// Sites the user chose to open despite a fake-site warning (this session only).
    pub allowed_hosts: Vec<String>,
    pub finished_downloads: Vec<u32>,
    pub open_browsers: usize,
    pub closing: bool,
}

thread_local! {
    pub static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Borrow state briefly. Never call into CEF while borrowed: CEF may call back into TP.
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

/// Turns address-bar input into a URL: a web address, or a DuckDuckGo search.
pub fn to_url(input: &str) -> String {
    let text = input.trim();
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
    // kae=d: DuckDuckGo's dark theme, to match TP.
    format!("https://duckduckgo.com/?q={}&kae=d", encode(text, ""))
}

// ---------- Window ----------

pub fn open_window() {
    let mut toolbar_client = client::TpClient::new(client::Kind::Toolbar);
    let settings = BrowserSettings { background_color: 0xFF000000, ..Default::default() };
    let toolbar = browser_view_create(
        Some(&mut toolbar_client),
        Some(&CefString::from(ui_url("toolbar.html").as_str())),
        Some(&settings),
        None,
        None,
        Some(&mut client::TpBrowserViewDelegate::new(false)),
    );
    with(|s| s.toolbar = toolbar);
    window_create_top_level(Some(&mut client::MainWindowDelegate::new()));
}

/// Called once the main window exists: lay out toolbar + tab area and open the first tab.
pub fn build_window(window: &Window) {
    window.set_title(Some(&CefString::from("TP")));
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
    });
    new_tab(&ui_url("newtab.html"));
    window.show();
}

pub fn new_tab(url: &str) {
    let mut tab_client = client::TpClient::new(client::Kind::Content);
    let view = browser_view_create(
        Some(&mut tab_client),
        Some(&CefString::from(url)),
        Some(&BrowserSettings::default()),
        None,
        None,
        Some(&mut client::TpBrowserViewDelegate::new(false)),
    );
    if let Some(view) = view {
        add_tab_view(view, url);
    }
}

pub fn add_tab_view(view: BrowserView, url: &str) {
    let (content, id) = with(|s| {
        s.next_id += 1;
        let id = s.next_id;
        s.tabs.push(Tab {
            id,
            view: view.clone(),
            title: "New Tab".into(),
            url: url.into(),
            favicon: String::new(),
            loading: true,
        });
        (s.content.clone(), id)
    });
    if let Some(content) = content {
        content.add_child_view(Some(&mut View::from(&view)));
    }
    activate(id);
}

pub fn activate(id: u32) {
    let tabs: Vec<(u32, BrowserView, bool)> = with(|s| {
        s.active = id;
        s.tabs.iter().map(|t| (t.id, t.view.clone(), is_ui_url(&t.url))).collect()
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
        let next = index.and_then(|i| s.tabs.get(i.min(s.tabs.len().saturating_sub(1)))).map(|t| t.id);
        (removed, next, s.content.clone(), s.window.clone(), s.closing)
    });
    let Some(removed) = removed else { return };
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

pub fn update_tab(browser: &Browser, change: impl FnOnce(&mut Tab)) {
    let Some(id) = tab_id(browser) else { return };
    with(|s| s.tabs.iter_mut().find(|t| t.id == id).map(change));
    render();
}

fn active_browser() -> Option<Browser> {
    with(|s| s.tabs.iter().find(|t| t.id == s.active).map(|t| t.view.clone())).and_then(|v| v.browser())
}

// ---------- Toolbar ----------

fn toolbar_js(code: &str) {
    let frame = with(|s| s.toolbar.clone()).and_then(|t| t.browser()).and_then(|b| b.main_frame());
    if let Some(frame) = frame {
        frame.execute_java_script(Some(&CefString::from(code)), Some(&CefString::from("")), 0);
    }
}

/// Sends the full tab list to the toolbar page.
pub fn render() {
    let (tabs, active_id, maximized) = with(|s| {
        let tabs: Vec<_> = s
            .tabs
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "url": if is_ui_url(&t.url) { "" } else { &t.url },
                    "favicon": t.favicon,
                    "loading": t.loading,
                })
            })
            .collect();
        (tabs, s.active, s.window.as_ref().is_some_and(|w| w.is_maximized() != 0))
    });
    let active = active_browser();
    let state = json!({
        "tabs": tabs,
        "active": active_id,
        "canBack": active.as_ref().is_some_and(|b| b.can_go_back() != 0),
        "canForward": active.as_ref().is_some_and(|b| b.can_go_forward() != 0),
        "maximized": maximized,
    });
    toolbar_js(&format!("tp.render({state})"));
}

pub fn toast(message: &str) {
    toolbar_js(&format!("tp.toast({})", json!(message)));
}

pub fn focus_address_bar() {
    if let Some(toolbar) = with(|s| s.toolbar.clone()) {
        toolbar.request_focus();
    }
    toolbar_js("tp.focusAddress()");
}

pub fn show_dev_tools(browser: &Browser, at: Option<Point>) {
    if let Some(host) = browser.host() {
        let mut devtools_client = client::TpClient::new(client::Kind::Content);
        host.show_dev_tools(None, Some(&mut devtools_client), None, at.as_ref());
    }
}

/// Commands sent by TP's own pages as `tp:<command> <argument>` console messages.
pub fn command(line: &str) {
    let (name, arg) = line.split_once(' ').unwrap_or((line, ""));
    let id = arg.parse::<u32>().ok();
    let active = active_browser();
    let window = with(|s| s.window.clone());
    match name {
        "ready" => render(),
        "new" => new_tab(&ui_url("newtab.html")),
        "activate" => id.into_iter().for_each(activate),
        "close" => id.into_iter().for_each(close_tab),
        "go" => {
            if let Some(frame) = active.as_ref().and_then(|b| b.main_frame()) {
                frame.load_url(Some(&CefString::from(to_url(arg).as_str())));
                frame.browser().and_then(|b| b.host()).inspect(|h| h.set_focus(1));
                with(|s| s.tabs.iter().find(|t| t.id == s.active).map(|t| t.view.clone()))
                    .inspect(|v| v.request_focus());
            }
        }
        "back" | "forward" | "reload" | "stop" | "devtools" => {
            let Some(b) = active else { return };
            match name {
                "back" => b.go_back(),
                "forward" => b.go_forward(),
                "reload" => b.reload(),
                "stop" => b.stop_load(),
                _ => show_dev_tools(&b, None),
            }
        }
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
            let host = arg.split("://").nth(1).and_then(|r| r.split(['/', ':', '?', '#']).next());
            if let (Some(host), Some(frame)) = (host, active.as_ref().and_then(|b| b.main_frame())) {
                with(|s| s.allowed_hosts.push(crate::shields::registrable_domain(host)));
                frame.load_url(Some(&CefString::from(arg)));
            }
        }
        _ => eprintln!("TP: unknown command {line}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_bar_input() {
        assert_eq!(to_url("example.com"), "https://example.com");
        assert_eq!(to_url("example.com/a b"), "https://duckduckgo.com/?q=example.com%2Fa%20b&kae=d");
        assert_eq!(to_url("https://x.org/path"), "https://x.org/path");
        assert_eq!(to_url("localhost:3000"), "http://localhost:3000");
        assert_eq!(to_url("192.168.1.1"), "http://192.168.1.1");
        assert_eq!(to_url("how to cook rice"), "https://duckduckgo.com/?q=how%20to%20cook%20rice&kae=d");
        assert_eq!(to_url("rust"), "https://duckduckgo.com/?q=rust&kae=d");
        assert_eq!(to_url("c++ & rust?"), "https://duckduckgo.com/?q=c%2B%2B%20%26%20rust%3F&kae=d");
        assert_eq!(to_url("  wikipedia.org  "), "https://wikipedia.org");
    }

    #[test]
    fn encoding_keeps_only_safe_characters() {
        assert_eq!(encode("C:/Users/Jöhn Smith/ui", "/:"), "C:/Users/J%C3%B6hn%20Smith/ui");
    }
}
