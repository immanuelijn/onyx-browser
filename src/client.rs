//! CEF callbacks for TP's toolbar and web pages, plus the window/view delegates.

use crate::{app, browser, shields};
use cef::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// TP's own toolbar page.
    Toolbar,
    /// Web pages: tabs, popups and DevTools.
    Content,
}

#[cfg(target_os = "windows")]
type OsEvent = sys::MSG;
#[cfg(not(target_os = "windows"))]
type OsEvent = sys::XEvent;

const MENU_INSPECT: i32 = 26500; // MENU_ID_USER_FIRST

// Key codes and modifier flags as CEF reports them (Windows virtual-key codes).
const SHIFT: u32 = 1 << 1;
const CTRL: u32 = 1 << 2;
const ALT: u32 = 1 << 3;

/// Runs `f` on the UI thread later; used where CEF forbids re-entrant navigation.
pub fn ui_task(f: impl FnOnce() + Send + 'static) {
    let mut task = ClosureTask::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_task(ThreadId::UI, Some(&mut task));
}

type Closure = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

wrap_task! {
    struct ClosureTask {
        closure: Closure,
    }

    impl Task {
        fn execute(&self) {
            if let Some(f) = self.closure.lock().ok().and_then(|mut c| c.take()) {
                f();
            }
        }
    }
}

/// CEF hands back owned UTF-16 strings; TP works with Rust strings.
pub fn owned(value: CefStringUserfree) -> String {
    CefString::from(&value).to_string()
}

fn text(value: Option<&CefString>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

wrap_client! {
    pub struct TpClient {
        kind: Kind,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(TpDisplayHandler::new(self.kind))
        }
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(TpLifeSpanHandler::new(self.kind))
        }
        fn load_handler(&self) -> Option<LoadHandler> {
            Some(TpLoadHandler::new())
        }
        fn keyboard_handler(&self) -> Option<KeyboardHandler> {
            Some(TpKeyboardHandler::new())
        }
        fn drag_handler(&self) -> Option<DragHandler> {
            (self.kind == Kind::Toolbar).then(TpDragHandler::new)
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            (self.kind == Kind::Content).then(TpRequestHandler::new)
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            (self.kind == Kind::Content).then(TpDownloadHandler::new)
        }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            (self.kind == Kind::Content).then(TpContextMenuHandler::new)
        }
    }
}

wrap_display_handler! {
    struct TpDisplayHandler {
        kind: Kind,
    }

    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let title = text(title);
            if let Some(browser) = browser {
                browser::update_tab(browser, |t| t.title = title);
            }
        }

        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            if frame.is_main() != 0 {
                let url = text(url);
                browser::update_tab(browser, |t| t.url = url);
            }
        }

        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let icon = icon_urls.and_then(first_string).unwrap_or_default();
            if let Some(browser) = browser {
                browser::update_tab(browser, |t| t.favicon = icon);
            }
        }

        /// TP's own pages talk to the browser with `console.log("tp:<command> <argument>")`.
        fn on_console_message(
            &self,
            browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let message = text(message);
            if let Some(report) = message.strip_prefix(shields::COSMETIC_PREFIX) {
                if self.kind == Kind::Content {
                    hide_generic_ads(browser, report);
                }
                return 1; // keep Shields' messages out of the page's console
            }
            let Some(command) = message.strip_prefix("tp:") else { return 0 };
            // Web pages can log "tp:" too: only obey the toolbar and TP's own pages.
            let page_url = browser
                .and_then(|b| b.main_frame())
                .map(|f| owned(f.url()))
                .unwrap_or_default();
            if self.kind == Kind::Toolbar || browser::is_ui_url(&page_url) {
                let command = command.to_string();
                ui_task(move || browser::command(&command));
            }
            1
        }
    }
}

wrap_life_span_handler! {
    struct TpLifeSpanHandler {
        kind: Kind,
    }

    impl LifeSpanHandler {
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            _target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            // Login popups (window.open with a size) must stay real windows so the site can
            // talk to them; links opening "in a new tab" become TP tabs.
            let as_window = target_disposition == WindowOpenDisposition::NEW_POPUP
                || target_disposition == WindowOpenDisposition::NEW_WINDOW;
            browser::with(|s| s.popup_as_window = as_window);
            0
        }

        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            browser::with(|s| s.open_browsers += 1);
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            // Tabs are removed by TP itself, so a page calling window.close() can't close the window.
            let tab = browser.and_then(|b| browser::tab_id(b));
            match tab {
                Some(id) => {
                    browser::remove_tab(id);
                    1
                }
                None => 0,
            }
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            if browser::with(|s| {
                s.open_browsers = s.open_browsers.saturating_sub(1);
                s.open_browsers == 0
            }) {
                quit_message_loop();
            }
            let _ = self.kind;
        }
    }
}

wrap_load_handler! {
    struct TpLoadHandler;

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            _can_go_back: ::std::os::raw::c_int,
            _can_go_forward: ::std::os::raw::c_int,
        ) {
            if let Some(browser) = browser {
                browser::update_tab(browser, |t| t.loading = is_loading != 0);
            }
        }

        // Shields, on-page part: hide ads that come from the site itself and run filter-list scriptlets.
        fn on_load_start(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            let Some(frame) = frame else { return };
            let url = owned(frame.url());
            let Some((setup, scriptlets)) = shields::page_scripts(&url, frame.is_main() != 0) else { return };
            let source = CefString::from(url.as_str());
            frame.execute_java_script(Some(&CefString::from(setup.as_str())), Some(&source), 0);
            if !scriptlets.is_empty() {
                // Separate call: a broken scriptlet must not stop the hiding styles.
                frame.execute_java_script(Some(&CefString::from(scriptlets.as_str())), Some(&source), 0);
            }
        }
    }
}

wrap_keyboard_handler! {
    struct TpKeyboardHandler;

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut OsEvent>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(event) = event else { return 0 };
            if event.type_ != KeyEventType::RAWKEYDOWN {
                return 0;
            }
            let mods = event.modifiers & (SHIFT | CTRL | ALT);
            let command = match (mods, event.windows_key_code) {
                (CTRL, 0x54) => "new",                        // Ctrl+T
                (CTRL, 0x57) | (CTRL, 0x73) => "close-active", // Ctrl+W, Ctrl+F4
                (CTRL, 0x4C) | (ALT, 0x44) => "address",      // Ctrl+L, Alt+D
                (CTRL, 0x09) => "next-tab",                   // Ctrl+Tab
                (m, 0x09) if m == CTRL | SHIFT => "prev-tab",
                (0, 0x74) | (CTRL, 0x52) => "reload",          // F5, Ctrl+R
                (ALT, 0x25) => "back",                        // Alt+Left
                (ALT, 0x27) => "forward",                     // Alt+Right
                (0, 0x7B) => "devtools",                      // F12
                (m, 0x49) if m == CTRL | SHIFT => "devtools", // Ctrl+Shift+I
                (CTRL, 0x50) => "print",                      // Ctrl+P
                _ => return 0,
            };
            let browser = browser.cloned();
            ui_task(move || match command {
                "close-active" => {
                    let active = browser::with(|s| s.active);
                    browser::close_tab(active);
                }
                "address" => browser::focus_address_bar(),
                "next-tab" | "prev-tab" => {
                    let next = browser::with(|s| {
                        let i = s.tabs.iter().position(|t| t.id == s.active)?;
                        let n = s.tabs.len();
                        let j = if command == "next-tab" { (i + 1) % n } else { (i + n - 1) % n };
                        Some(s.tabs[j].id)
                    });
                    next.into_iter().for_each(browser::activate);
                }
                "print" => {
                    if let Some(host) = browser.and_then(|b| b.host()) {
                        host.print();
                    }
                }
                other => browser::command(other),
            });
            1
        }
    }
}

wrap_drag_handler! {
    struct TpDragHandler;

    impl DragHandler {
        /// Lets the empty parts of the toolbar move the window (CSS `-webkit-app-region: drag`).
        fn on_draggable_regions_changed(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            if let Some(window) = browser::with(|s| s.window.clone()) {
                window.set_draggable_regions(regions);
            }
        }
    }
}

wrap_request_handler! {
    struct TpRequestHandler;

    impl RequestHandler {
        /// Fake-site check before any page opens.
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            _is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let (Some(frame), Some(request)) = (frame, request) else { return 0 };
            if frame.is_main() == 0 {
                return 0;
            }
            let url = owned(request.url());
            let Some(host) = url
                .strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"))
                .and_then(|rest| rest.split(['/', ':', '?', '#']).next())
            else {
                return 0;
            };
            let Some(target) = shields::find_lookalike(host) else { return 0 };
            let domain = shields::registrable_domain(host);
            if browser::with(|s| s.allowed_hosts.contains(&domain)) {
                return 0;
            }
            let warning = format!(
                "{}?url={}&target={}",
                browser::ui_url("warn.html"),
                browser::encode(&url, ""),
                target
            );
            let browser = browser.cloned();
            ui_task(move || {
                if let Some(frame) = browser.and_then(|b| b.main_frame()) {
                    frame.load_url(Some(&CefString::from(warning.as_str())));
                }
            });
            1
        }

        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(ShieldsHandler::new())
        }
    }
}

wrap_resource_request_handler! {
    struct ShieldsHandler;

    impl ResourceRequestHandler {
        /// Ad and tracker blocking. Runs on the network thread, so no TP state here.
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let kind = match request.resource_type() {
                ResourceType::MAIN_FRAME => return ReturnValue::CONTINUE, // never block the page itself
                ResourceType::SUB_FRAME => "sub_frame",
                ResourceType::STYLESHEET => "stylesheet",
                ResourceType::SCRIPT | ResourceType::WORKER | ResourceType::SHARED_WORKER => "script",
                ResourceType::IMAGE | ResourceType::FAVICON => "image",
                ResourceType::FONT_RESOURCE => "font",
                ResourceType::MEDIA => "media",
                ResourceType::XHR => "xhr",
                ResourceType::PING | ResourceType::CSP_REPORT => "ping",
                ResourceType::OBJECT | ResourceType::PLUGIN_RESOURCE => "object",
                _ => "other",
            };
            let page = browser
                .and_then(|b| b.main_frame())
                .map(|f| owned(f.url()))
                .unwrap_or_default();
            if shields::should_block(&owned(request.url()), &page, kind) {
                ReturnValue::CANCEL
            } else {
                ReturnValue::CONTINUE
            }
        }
    }
}

wrap_download_handler! {
    struct TpDownloadHandler;

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            1
        }

        /// Saves straight to the Downloads folder, never overwriting an existing file.
        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            _download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(callback) = callback else { return 0 };
            let suggested = text(suggested_name);
            let name = std::path::Path::new(&suggested)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "download".into());
            let path = unique_path(&app::downloads_dir(), &name);
            callback.cont(Some(&CefString::from(path.to_string_lossy().as_ref())), 0);
            browser::toast(&format!("Downloading {name}"));
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            if item.is_complete() == 0 {
                return;
            }
            let id = item.id();
            let first_time = browser::with(|s| {
                let new = !s.finished_downloads.contains(&id);
                s.finished_downloads.push(id);
                new
            });
            if first_time {
                let path = owned(item.full_path());
                let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
                browser::toast(&format!("Downloaded {}", name.unwrap_or(path)));
            }
        }
    }
}

pub fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(name);
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (0..)
        .map(|n| if n == 0 { dir.join(name) } else { dir.join(format!("{stem} ({n}){ext}")) })
        .find(|p| !p.exists())
        .expect("endless range")
}

wrap_context_menu_handler! {
    struct TpContextMenuHandler;

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            if let Some(model) = model {
                model.add_separator();
                model.add_item(MENU_INSPECT, Some(&CefString::from("Inspect")));
            }
        }

        fn on_context_menu_command(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            command_id: ::std::os::raw::c_int,
            _event_flags: EventFlags,
        ) -> ::std::os::raw::c_int {
            let (Some(browser), Some(params)) = (browser, params) else { return 0 };
            if command_id != MENU_INSPECT {
                return 0;
            }
            browser::show_dev_tools(browser, Some(Point { x: params.xcoord(), y: params.ycoord() }));
            1
        }
    }
}

// ---------- Views delegates ----------

wrap_browser_view_delegate! {
    pub struct TpBrowserViewDelegate {
        devtools: bool,
    }

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn on_popup_browser_view_created(
            &self,
            _browser_view: Option<&mut BrowserView>,
            popup_browser_view: Option<&mut BrowserView>,
            is_devtools: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let Some(popup) = popup_browser_view.cloned() else { return 0 };
            let as_window = is_devtools != 0 || browser::with(|s| std::mem::take(&mut s.popup_as_window));
            if as_window {
                window_create_top_level(Some(&mut PopupWindowDelegate::new(popup, is_devtools != 0)));
            } else {
                browser::add_tab_view(popup, "");
            }
            1
        }

        fn delegate_for_popup_browser_view(
            &self,
            _browser_view: Option<&mut BrowserView>,
            _settings: Option<&BrowserSettings>,
            _client: Option<&mut Client>,
            is_devtools: ::std::os::raw::c_int,
        ) -> Option<BrowserViewDelegate> {
            Some(TpBrowserViewDelegate::new(is_devtools != 0))
        }

        fn browser_runtime_style(&self) -> RuntimeStyle {
            // TP draws all browser UI itself; CEF only supports DevTools in Chrome style.
            if self.devtools { RuntimeStyle::CHROME } else { RuntimeStyle::ALLOY }
        }
    }
}

wrap_window_delegate! {
    pub struct MainWindowDelegate {}

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 1280, height: 820 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(window) = window {
                browser::build_window(window);
            }
        }

        fn on_window_bounds_changed(&self, _window: Option<&mut Window>, _new_bounds: Option<&Rect>) {
            browser::render(); // updates the maximize/restore button
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            1 // TP's toolbar is the title bar
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }

        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            browser::close_all_tabs() as _
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

// A separate window for login popups and DevTools.
wrap_window_delegate! {
    struct PopupWindowDelegate {
        view: BrowserView,
        devtools: bool,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: 980, height: 720 }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            window.set_title(Some(&CefString::from(if self.devtools { "TP DevTools" } else { "TP" })));
            window.add_child_view(Some(&mut View::from(&self.view)));
            window.show();
        }

        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            match self.view.browser().and_then(|b| b.host()) {
                Some(host) => host.try_close_browser(),
                None => 1,
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            if self.devtools { RuntimeStyle::CHROME } else { RuntimeStyle::ALLOY }
        }
    }
}

// A panel with a fixed height (the toolbar area).
wrap_panel_delegate! {
    pub struct FixedHeightPanel {
        height: i32,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            // Width 1, not 0: CEF ignores an "empty" size. The layout stretches the width anyway.
            Size { width: 1, height: self.height }
        }
    }

    impl PanelDelegate {}
}

/// A page reported the class and id names it uses: hide the ones generic ad rules match.
fn hide_generic_ads(browser: Option<&mut Browser>, report: &str) {
    let Some(frame) = browser.and_then(|b| b.main_frame()) else { return };
    let Ok(names) = serde_json::from_str::<serde_json::Value>(report) else { return };
    let list = |key: &str| -> Vec<String> {
        names[key].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).take(3000).collect()
    };
    let url = owned(frame.url());
    let css = shields::generic_css(&url, &list("c"), &list("i"));
    if css.is_empty() {
        return;
    }
    let Ok(css) = serde_json::to_string(&css) else { return };
    let code = format!("window.__tpShields && window.__tpShields({css});");
    frame.execute_java_script(Some(&CefString::from(code.as_str())), Some(&CefString::from(url.as_str())), 0);
}

// shortcut: reads the list through CEF's C API because cef 158.1's CefStringList clone/iter
// copies the opaque handle and returns nothing for borrowed lists; drop once cef-rs fixes it.
fn first_string(list: &mut CefStringList) -> Option<String> {
    let raw: *mut sys::_cef_string_list_t = list.into();
    if raw.is_null() || unsafe { sys::cef_string_list_size(raw) } == 0 {
        return None;
    }
    let mut value: sys::cef_string_t = unsafe { std::mem::zeroed() };
    if unsafe { sys::cef_string_list_value(raw, 0, &mut value) } == 0 {
        return None;
    }
    let text = CefString::from(&value as *const sys::cef_string_t).to_string();
    unsafe { sys::cef_string_utf16_clear(&mut value) };
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_never_overwrite() {
        let dir = std::env::temp_dir().join("tp-unique-path-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("file.zip"), b"x").unwrap();
        assert_eq!(unique_path(&dir, "file.zip"), dir.join("file (1).zip"));
        assert_eq!(unique_path(&dir, "other.zip"), dir.join("other.zip"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
