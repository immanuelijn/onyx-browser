//! CEF callbacks for Onyx's toolbar and web pages, plus the window/view delegates.

use crate::{app, browser, menus, renderer, shields, store};
use cef::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering}};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Onyx's own window parts: toolbar, sidebar and menus.
    Toolbar,
    /// Web pages: tabs, popups and DevTools.
    Content,
}

// The native key event as cef-rs passes it to on_pre_key_event.
#[cfg(target_os = "windows")]
type OsEvent<'a> = Option<&'a mut sys::MSG>;
#[cfg(target_os = "linux")]
type OsEvent<'a> = Option<&'a mut sys::XEvent>;
#[cfg(target_os = "macos")]
type OsEvent<'a> = *mut u8;

// Page context menu items (MENU_ID_USER_FIRST and up).
const MENU_INSPECT: i32 = 26500;
const MENU_LINK_TAB: i32 = 26501;
const MENU_LINK_PRIVATE: i32 = 26502;
const MENU_SEARCH: i32 = 26503;
const MENU_IMAGE_TAB: i32 = 26504;
const MENU_LINK_INSTANCE: i32 = 26509;
const MENU_LINK_PANEL: i32 = 26510;
const MENU_COPY_LINK: i32 = 26505;
const MENU_NOTE: i32 = 26511;

// Key codes and modifier flags as CEF reports them (Windows virtual-key codes).
const SHIFT: u32 = 1 << 1;
const CTRL: u32 = 1 << 2;
const ALT: u32 = 1 << 3;
const COMMAND: u32 = 1 << 7; // macOS Cmd
const ALTGR: u32 = 1 << 12;

/// Runs `f` on the UI thread later; used where CEF forbids re-entrant navigation.
pub fn ui_task(f: impl FnOnce() + Send + 'static) {
    let mut task = ClosureTask::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_task(ThreadId::UI, Some(&mut task));
}

/// Runs `f` on the UI thread after `ms` milliseconds.
pub fn ui_task_later(ms: i64, f: impl FnOnce() + Send + 'static) {
    let mut task = ClosureTask::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_delayed_task(ThreadId::UI, Some(&mut task), ms);
}

static RENDER_QUEUED: AtomicBool = AtomicBool::new(false);

/// Updates the toolbar soon, at most a few times a second (blocked counts change very often).
fn render_soon() {
    if !RENDER_QUEUED.swap(true, Ordering::AcqRel) {
        ui_task_later(250, || {
            RENDER_QUEUED.store(false, Ordering::Release);
            browser::render();
        });
    }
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

/// CEF hands back owned UTF-16 strings; Onyx works with Rust strings.
pub fn owned(value: CefStringUserfree) -> String {
    CefString::from(&value).to_string()
}

fn text(value: Option<&CefString>) -> String {
    value.map(|v| v.to_string()).unwrap_or_default()
}

wrap_client! {
    pub struct OnyxClient {
        kind: Kind,
    }

    impl Client {
        fn permission_handler(&self) -> Option<PermissionHandler> {
            (self.kind == Kind::Content).then(OnyxPermissionHandler::new)
        }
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
            Some(TpRequestHandler::new(self.kind))
        }
        fn download_handler(&self) -> Option<DownloadHandler> {
            (self.kind == Kind::Content).then(TpDownloadHandler::new)
        }
        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            (self.kind == Kind::Content).then(TpContextMenuHandler::new)
        }
        fn find_handler(&self) -> Option<FindHandler> {
            (self.kind == Kind::Content).then(OnyxFindHandler::new)
        }

        /// A page's frame started or stopped making sound (see renderer.rs).
        fn on_process_message_received(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let (Some(browser), Some(frame), Some(message)) = (browser, frame, message) else { return 0 };
            if owned(message.name()) == renderer::COMMAND_MESSAGE {
                // The frame that sent it must be one of Onyx's own pages, judged by its own address
                // (not the tab's: a page that is leaving could otherwise speak for the one replacing it).
                if frame.is_main() != 0 && browser::is_ui_url(&owned(frame.url())) {
                    let line = message.argument_list().map(|a| owned(a.string(0))).unwrap_or_default();
                    let source = Some(browser.clone());
                    ui_task(move || browser::command(&line, source));
                }
                return 1;
            }
            if owned(message.name()) == renderer::LOGIN_MESSAGE {
                // The site is the frame's own address, never something the page says.
                let args: Vec<String> = message.argument_list().map(|a| (0..a.size().min(5)).map(|i| owned(a.string(i))).collect()).unwrap_or_default();
                let (url, main) = (owned(frame.url()), frame.is_main() != 0);
                let browser = browser.clone();
                ui_task(move || browser::login_report(&browser, &url, main, &args));
                return 1;
            }
            if owned(message.name()) != renderer::AUDIO_MESSAGE {
                return 0;
            }
            let audible = message.argument_list().is_some_and(|a| a.bool(0) != 0);
            let frame_id = owned(frame.identifier());
            browser::update_tab(browser, |t| {
                t.audible.retain(|f| *f != frame_id);
                if audible {
                    t.audible.push(frame_id);
                }
            });
            1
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
            let Some(browser) = browser else { return };
            if !browser::is_private(browser) {
                if let Some(frame) = browser.main_frame() {
                    store::set_title(&owned(frame.url()), &title);
                }
            }
            browser::update_tab(browser, |t| t.title = title);
        }

        fn on_address_change(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            let (Some(browser), Some(frame)) = (browser, frame) else { return };
            if frame.is_main() != 0 {
                let url = text(url);
                if !browser::is_private(browser) && browser::tab_id(browser).is_some() {
                    store::add_visit(&url);
                }
                browser::update_tab(browser, |t| t.url = url);
            }
        }

        /// A page (usually a video) asks for full screen, or leaves it.
        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            if self.kind == Kind::Content {
                browser::set_fullscreen(fullscreen != 0);
            }
        }

        fn on_favicon_urlchange(&self, browser: Option<&mut Browser>, icon_urls: Option<&mut CefStringList>) {
            let icon = icon_urls.and_then(first_string).unwrap_or_default();
            let Some(browser) = browser else { return };
            save_icon(browser, &icon);
            browser::update_tab(browser, |t| t.favicon = icon);
        }

        /// Shields' on-page script reports class and id names here. (Onyx's own pages send commands
        /// with window.onyxNative, see renderer.rs: anything can write to the console.)
        fn on_console_message(
            &self,
            browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let message = text(message);
            if let Some(report) = message.strip_prefix(crate::activity::PREFIX) {
                if let Some(browser) = browser.filter(|_| self.kind == Kind::Content) {
                    crate::activity::note_report(browser.identifier(), report);
                }
                return 1; // and out of the page's console
            }
            if let Some(report) = message.strip_prefix(browser::FIND_PREFIX) {
                if let Some(browser) = browser.filter(|_| self.kind == Kind::Content) {
                    browser::find_all_report(browser, report);
                }
                return 1;
            }
            if let Some(report) = message.strip_prefix(shields::COSMETIC_PREFIX) {
                if self.kind == Kind::Content {
                    hide_generic_ads(browser, report);
                }
                return 1; // keep Shields' messages out of the page's console
            }
            0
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
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            // A page opening another tab or window needs the user's yes (browser::may_open_popup).
            // Ctrl+click and middle click are the user asking for a tab themselves.
            let asked_for = user_gesture != 0 && target_disposition == WindowOpenDisposition::NEW_BACKGROUND_TAB;
            if self.kind == Kind::Content && !asked_for {
                if let Some(browser) = browser {
                    if !browser::may_open_popup(browser, &text(target_url)) {
                        return 1;
                    }
                }
            }
            // Login popups (window.open with a size) must stay real windows so the site can
            // talk to them; links opening "in a new tab" become Onyx tabs.
            let popup = match target_disposition {
                WindowOpenDisposition::NEW_POPUP | WindowOpenDisposition::NEW_WINDOW => browser::Popup::Window,
                WindowOpenDisposition::NEW_BACKGROUND_TAB => browser::Popup::BackgroundTab,
                _ => browser::Popup::ForegroundTab,
            };
            browser::with(|s| s.popup = popup);
            if let Some(extra_info) = extra_info {
                *extra_info = renderer::to_dictionary(&shields::config());
            }
            0
        }

        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            browser::with(|s| s.open_browsers += 1);
        }

        fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
            // Tabs are removed by Onyx itself, so a page calling window.close() can't close the window.
            let tab = browser.and_then(|b| browser::tab_id(b));
            match tab {
                Some(id) => {
                    // Removing the tab's view finishes the close. Not from inside this callback:
                    // pages with a pagehide handler then never close (and Onyx never quits).
                    ui_task(move || browser::remove_tab(id));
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
                // Last window: if an update was downloaded, apply it silently as we exit.
                browser::apply_update_on_exit();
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
                if is_loading == 0 {
                    browser::login_page_loaded(browser);
                }
            }
        }

        // Shields, on-page part: hide ads that come from the site itself and run filter-list scriptlets.
        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            let Some(frame) = frame else { return };
            if frame.is_main() != 0 {
                // A new page: the old one's sound stopped with it (its last report may never arrive).
                if let Some(browser) = browser {
                    browser::update_tab(browser, |t| t.audible.clear());
                }
            }
            let url = owned(frame.url());
            if url.starts_with("http") {
                // page.js (already in the page, switched off) learns which of its features are on. Sent from
                // here because a page process only knows the settings from when its tab was made.
                let on = |flag: &std::sync::atomic::AtomicBool, letter: &'static str| if flag.load(std::sync::atomic::Ordering::Relaxed) { letter } else { "" };
                let flags = format!("dispatchEvent(new CustomEvent('onyx-page', {{ detail: '{}{}' }}));", on(&shields::PIP_BUTTON, "p"), on(&shields::GESTURES, "g"));
                frame.execute_java_script(Some(&CefString::from(flags.as_str())), Some(&CefString::from("")), 0);
            }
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
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: OsEvent<'_>,
            _is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(event) = event else { return 0 };
            // AltGr is Ctrl+Alt on Windows: AltGr+Q types @ on German keyboards, it's no shortcut.
            if event.type_ != KeyEventType::RAWKEYDOWN || event.modifiers & ALTGR != 0 {
                return 0;
            }
            let Some(command) = shortcut(modifiers(event.modifiers, event.windows_key_code), event.windows_key_code) else { return 0 };
            if command == "exit-fullscreen" && !browser::with(|s| s.fullscreen) {
                return 0; // Esc belongs to the page
            }
            ui_task(move || match command.as_str() {
                "address" => browser::focus_address_bar(),
                "exit-fullscreen" => browser::set_fullscreen(false),
                "next-tab" | "prev-tab" => {
                    let next = browser::with(|s| {
                        let i = s.tabs.iter().position(|t| t.id == s.active)?;
                        let n = s.tabs.len();
                        let j = if command == "next-tab" { (i + 1) % n } else { (i + n - 1) % n };
                        Some(s.tabs[j].id)
                    });
                    next.into_iter().for_each(browser::activate);
                }
                tab if tab.starts_with("tab-") => {
                    // Ctrl+1..8: that tab; Ctrl+9: the last one.
                    let n: usize = tab[4..].parse().unwrap_or(1);
                    let id = browser::with(|s| if n == 9 { s.tabs.last() } else { s.tabs.get(n - 1) }.map(|t| t.id));
                    id.into_iter().for_each(browser::activate);
                }
                other => browser::command(other, None),
            });
            1
        }
    }
}

/// The modifiers Onyx's shortcuts look at. On macOS Cmd plays Ctrl's part (Cmd+T, Cmd+W...),
/// and Ctrl only counts for Ctrl+Tab.
fn modifiers(flags: u32, key: i32) -> u32 {
    if cfg!(target_os = "macos") {
        let ctrl = flags & COMMAND != 0 || (flags & CTRL != 0 && key == 0x09);
        flags & (SHIFT | ALT) | if ctrl { CTRL } else { 0 }
    } else {
        flags & (SHIFT | CTRL | ALT)
    }
}

/// Onyx's keyboard shortcuts (Windows virtual-key codes), as commands.
fn shortcut(mods: u32, key: i32) -> Option<String> {
    if cfg!(target_os = "macos") {
        let mac = match (mods, key) {
            (CTRL, 0xDB) => Some("back"),                         // Cmd+[
            (CTRL, 0xDD) => Some("forward"),                      // Cmd+]
            (m, 0x25) if m == CTRL | ALT => Some("prev-tab"),     // Cmd+Option+Left
            (m, 0x27) if m == CTRL | ALT => Some("next-tab"),     // Cmd+Option+Right
            (CTRL, 0xBC) => Some("open settings"),                // Cmd+,
            (CTRL, 0x59) => Some("open history"),                 // Cmd+Y
            (CTRL, 0x4D) => Some("min"),                          // Cmd+M
            (m, 0x49) if m == CTRL | ALT => Some("devtools"),     // Cmd+Option+I
            // Cmd+H hides Onyx (menu bar); Option+arrows move by word in text fields.
            (CTRL, 0x48) | (ALT, _) => return None,
            _ => None,
        };
        if let Some(command) = mac {
            return Some(command.into());
        }
    }
    let command = match (mods, key) {
        (CTRL, 0x54) => "new",                                   // Ctrl+T
        (m, 0x4E) if m == CTRL | SHIFT => "private",             // Ctrl+Shift+N
        (m, 0x51) if m == CTRL | ALT => "new-instance",          // Ctrl+Alt+Q
        (m, 0x54) if m == CTRL | SHIFT => "reopen",              // Ctrl+Shift+T
        (CTRL, 0x57) | (CTRL, 0x73) => "close-active",           // Ctrl+W, Ctrl+F4
        (CTRL, 0x4C) | (ALT, 0x44) | (0, 0x75) => "address",     // Ctrl+L, Alt+D, F6
        (CTRL, 0x09) | (CTRL, 0x22) => "next-tab",               // Ctrl+Tab, Ctrl+PageDown
        (m, 0x09) if m == CTRL | SHIFT => "prev-tab",
        (CTRL, 0x21) => "prev-tab",                              // Ctrl+PageUp
        (CTRL, k @ 0x31..=0x39) => return Some(format!("tab-{}", k - 0x30)), // Ctrl+1..9
        (0, 0x74) | (CTRL, 0x52) => "reload",                    // F5, Ctrl+R
        (SHIFT, 0x74) | (CTRL, 0x74) => "hard-reload",           // Shift+F5, Ctrl+F5
        (m, 0x52) if m == CTRL | SHIFT => "hard-reload",         // Ctrl+Shift+R
        (ALT, 0x25) => "back",                                   // Alt+Left
        (ALT, 0x27) => "forward",                                // Alt+Right
        (ALT, 0x24) => "home",                                   // Alt+Home
        (0, 0x7B) => "devtools",                                 // F12
        (m, 0x49) if m == CTRL | SHIFT => "devtools",            // Ctrl+Shift+I
        (CTRL, 0x55) => "view-source",                           // Ctrl+U
        (CTRL, 0x50) => "print",                                 // Ctrl+P
        (m, 0x41) if m == CTRL | SHIFT => "search-tabs",         // Ctrl+Shift+A
        (m, 0x53) if m == CTRL | SHIFT => "screenshot",          // Ctrl+Shift+S
        (0, 0x78) => "reader",                                   // F9
        (CTRL, 0x4B) => "palette",                               // Ctrl+K
        (m, 0x46) if m == CTRL | SHIFT => "find-all-ask",        // Ctrl+Shift+F
        (m, 0x58) if m == CTRL | SHIFT | ALT => "panic",         // Ctrl+Alt+Shift+X
        (CTRL, 0x46) => "find-open",                             // Ctrl+F
        (0, 0x72) | (CTRL, 0x47) => "find-next",                 // F3, Ctrl+G
        (SHIFT, 0x72) => "find-prev",                            // Shift+F3
        (m, 0x47) if m == CTRL | SHIFT => "find-prev",           // Ctrl+Shift+G
        (CTRL, 0x44) => "bookmark",                              // Ctrl+D
        (CTRL, 0x48) => "open history",                          // Ctrl+H
        (CTRL, 0x4A) => "open downloads",                        // Ctrl+J
        (m, 0x4F) if m == CTRL | SHIFT => "open bookmarks",      // Ctrl+Shift+O
        (m, 0x2E) if m == CTRL | SHIFT => "open settings",       // Ctrl+Shift+Delete
        (CTRL, 0xBB) | (CTRL, 0x6B) => "zoom-in",                // Ctrl+=, Ctrl+numpad +
        (m, 0xBB) if m == CTRL | SHIFT => "zoom-in",             // Ctrl++
        (CTRL, 0xBD) | (CTRL, 0x6D) => "zoom-out",               // Ctrl+-, Ctrl+numpad -
        (CTRL, 0x30) | (CTRL, 0x60) => "zoom-reset",             // Ctrl+0
        (0, 0x7A) => "fullscreen",                               // F11
        (0, 0x1B) => "exit-fullscreen",                          // Esc (only while full screen)
        (CTRL, 0x4D) => "mute-active",                           // Ctrl+M
        _ => return None,
    };
    Some(command.into())
}

wrap_drag_handler! {
    struct TpDragHandler;

    impl DragHandler {
        /// Nothing may be dropped on the toolbar, sidebar, menus or dialogs: by default CEF would
        /// open a dropped link or file right there, inside Onyx's trusted views.
        fn on_drag_enter(&self, _browser: Option<&mut Browser>, _drag_data: Option<&mut DragData>, _mask: DragOperationsMask) -> ::std::os::raw::c_int {
            1
        }

        /// Lets the empty parts of the toolbar move the window (CSS `-webkit-app-region: drag`).
        fn on_draggable_regions_changed(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            regions: Option<&[DraggableRegion]>,
        ) {
            if let Some(browser) = browser {
                browser::set_drag_regions(browser, regions.unwrap_or_default());
            }
        }
    }
}

wrap_request_handler! {
    struct TpRequestHandler {
        kind: Kind,
    }

    impl RequestHandler {
        fn on_render_process_terminated(
            &self,
            browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            if let Some(browser) = browser.filter(|_| self.kind == Kind::Content).map(|b| b.clone()) {
                ui_task(move || browser::tab_crashed(&browser));
            }
        }

        /// Ctrl+click, middle click and Shift+click on a link: an Onyx tab (in the background for
        /// the first two). Without this the link just loads in the same tab.
        fn on_open_urlfrom_tab(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            target_url: Option<&CefString>,
            target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let url = text(target_url);
            let Some(browser) = browser.filter(|_| self.kind == Kind::Content && (url.starts_with("https://") || url.starts_with("http://"))) else { return 0 };
            let (private, focus) = (browser::is_private(browser), target_disposition != WindowOpenDisposition::NEW_BACKGROUND_TAB);
            ui_task(move || browser::open_tab(&url, private, None, focus));
            1
        }

        /// Where pages may go: Onyx's own views only show Onyx's pages; tabs get the fake-site check.
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            _is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let (Some(frame), Some(request)) = (frame, request) else { return 0 };
            let url = owned(request.url());
            if self.kind == Kind::Toolbar {
                return (!browser::is_ui_url(&url)) as i32; // 1 cancels
            }
            if frame.is_main() == 0 {
                return 0;
            }
            if blocked_local_file(&url) {
                ui_task(|| browser::toast("Onyx doesn't open web pages saved on this computer: they could read Onyx's settings."));
                return 1;
            }
            // host_of drops "user:password@", which would otherwise hide the real host from the check.
            let Some(host) = shields::host_of(&url) else { return 0 };
            let Some(target) = shields::find_lookalike(&host) else { return 0 };
            let domain = shields::registrable_domain(&host);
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
            request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            let initiator = request_initiator.map(|i| i.to_string()).unwrap_or_default();
            Some(ShieldsHandler::new(initiator, Default::default()))
        }
    }
}

wrap_resource_handler! {
    // Serves a redirect stand-in from memory: an empty image, a silent clip or a do-nothing ad script.
    struct StandInHandler {
        mime: String,
        body: Arc<Vec<u8>>,
        sent: Arc<Mutex<usize>>,
    }

    impl ResourceHandler {
        fn open(
            &self,
            _request: Option<&mut Request>,
            handle_request: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            if let Some(handle) = handle_request {
                *handle = 1;
            }
            1
        }

        fn response_headers(
            &self,
            response: Option<&mut Response>,
            response_length: Option<&mut i64>,
            _redirect_url: Option<&mut CefString>,
        ) {
            if let Some(response) = response {
                response.set_status(200);
                response.set_status_text(Some(&CefString::from("OK")));
                response.set_mime_type(Some(&CefString::from(self.mime.as_str())));
                // Ad scripts are often loaded with crossorigin="anonymous".
                response.set_header_by_name(Some(&CefString::from("Access-Control-Allow-Origin")), Some(&CefString::from("*")), 1);
            }
            if let Some(length) = response_length {
                *length = self.body.len() as i64;
            }
        }

        fn read(
            &self,
            data_out: *mut u8,
            bytes_to_read: ::std::os::raw::c_int,
            bytes_read: Option<&mut ::std::os::raw::c_int>,
            _callback: Option<&mut ResourceReadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(bytes_read), Ok(want)) = (bytes_read, usize::try_from(bytes_to_read)) else { return 0 };
            let mut sent = self.sent.lock().unwrap();
            let chunk = &self.body[*sent..(*sent + want).min(self.body.len())];
            // SAFETY: CEF hands us a buffer of bytes_to_read bytes, and chunk is no longer than that.
            unsafe { std::ptr::copy_nonoverlapping(chunk.as_ptr(), data_out, chunk.len()) };
            *sent += chunk.len();
            *bytes_read = chunk.len() as _;
            (!chunk.is_empty()) as _
        }
    }
}

/// Recent download starts per browser: at most 5 in 30 seconds.
static DOWNLOAD_STARTS: Mutex<Vec<(i32, std::time::Instant)>> = Mutex::new(Vec::new());

fn download_allowed(browser_id: i32, now: std::time::Instant) -> bool {
    let Ok(mut starts) = DOWNLOAD_STARTS.lock() else { return true };
    starts.retain(|(_, at)| now.duration_since(*at).as_secs() < 30);
    if starts.iter().filter(|(id, _)| *id == browser_id).count() >= 5 {
        return false;
    }
    starts.push((browser_id, now));
    true
}

/// Files that run code when opened, or load next to programs that do (DLLs).
fn risky_download(name: &str) -> bool {
    const RISKY: [&str; 30] = [
        "exe", "msi", "msix", "appx", "dll", "sys", "scr", "com", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse",
        "wsf", "wsh", "hta", "lnk", "url", "reg", "jar", "html", "htm", "xhtml", "svg", "mht", "app", "pkg",
    ];
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    RISKY.contains(&ext.as_str()) || ["dmg", "command", "sh", "iso", "img"].contains(&ext.as_str())
}

/// Local files a tab may not open: anything that runs scripts as file://, which shares storage
/// with Onyx's own pages. Pictures, video, PDFs and text still open.
fn blocked_local_file(url: &str) -> bool {
    if !url.to_ascii_lowercase().starts_with("file:") || browser::is_ui_url(url) {
        return false;
    }
    let path = url.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
    let safe = [".pdf", ".txt", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".avif", ".bmp", ".ico", ".mp4", ".webm", ".mp3", ".wav", ".ogg", ".m4a", ".json", ".csv", ".log", ".md"];
    !safe.iter().any(|ext| path.ends_with(ext))
}

wrap_resource_request_handler! {
    struct ShieldsHandler {
        // Origin that started the request: the page address while a tab's first page still loads.
        initiator: String,
        // A harmless stand-in (mime type, body) to serve instead of a blocked resource.
        stand_in: Arc<Mutex<Option<(String, Vec<u8>)>>>,
    }

    impl ResourceRequestHandler {
        /// Ad and tracker blocking. Runs on the network thread, so no browser::State here.
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let browser_id = browser.as_ref().map(|b| b.identifier());
            let url = owned(request.url());
            if request.resource_type() == ResourceType::MAIN_FRAME {
                // A new page: never block it, but count from zero and clean tracking from its address.
                if let Some(id) = browser_id {
                    shields::reset_page(id);
                    render_soon();
                }
                if shields::strips_links(&url) {
                    if let Some(clean) = shields::strip_tracking(&url) {
                        if let Some(id) = browser_id {
                            crate::activity::note(id, "The link you followed carried tracking tags. Onyx removed them.", format!("{url}\n-> {clean}"));
                        }
                        request.set_url(Some(&CefString::from(clean.as_str())));
                    }
                }
                if shields::sends_gpc(&url) {
                    request.set_header_by_name(Some(&CefString::from("Sec-GPC")), Some(&CefString::from("1")), 1);
                }
                return ReturnValue::CONTINUE;
            }
            let kind = match request.resource_type() {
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
                .filter(|u| u.starts_with("http"))
                .unwrap_or_else(|| self.initiator.clone());
            let verdict = shields::check(&url, &page, kind);
            if verdict != shields::Verdict::Allow {
                if let Some(id) = browser_id {
                    shields::count_block(id, &url);
                    let host = shields::host_of(&url).unwrap_or_default();
                    crate::activity::note(id, format!("Tried to load an ad or tracker from {host}. Onyx blocked it."), format!("{kind} request blocked: {url}"));
                    render_soon();
                }
            }
            match verdict {
                shields::Verdict::Allow => {}
                shields::Verdict::Block => return ReturnValue::CANCEL,
                // Pages that check whether their ad script ran get a stand-in that never reaches the network.
                shields::Verdict::Redirect(mime, body) => {
                    *self.stand_in.lock().unwrap() = Some((mime, body));
                    return ReturnValue::CONTINUE;
                }
            }
            if shields::sends_gpc(&page) {
                request.set_header_by_name(Some(&CefString::from("Sec-GPC")), Some(&CefString::from("1")), 1);
            }
            ReturnValue::CONTINUE
        }

        fn resource_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
        ) -> Option<ResourceHandler> {
            let (mime, body) = self.stand_in.lock().unwrap().take()?;
            Some(StandInHandler::new(mime, Arc::new(body), Default::default()))
        }
    }
}

wrap_download_handler! {
    struct TpDownloadHandler;

    impl DownloadHandler {
        /// A page may start a few downloads; one that keeps going (a flood of files) is stopped.
        fn can_download(
            &self,
            browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            let id = browser.map(|b| b.identifier()).unwrap_or(0);
            let allowed = download_allowed(id, std::time::Instant::now());
            if !allowed {
                ui_task(|| browser::toast("Onyx stopped this page from downloading more files."));
            }
            allowed as i32
        }

        /// Saves straight to the Downloads folder, never overwriting an existing file. Programs,
        /// scripts and web pages ask first (the system's Save dialog), so no page can drop one silently.
        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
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
            callback.cont(Some(&CefString::from(path.to_string_lossy().as_ref())), risky_download(&name) as i32);
            if let Some(item) = download_item {
                let download = browser::Download {
                    id: item.id(),
                    name: name.clone(),
                    path: path.to_string_lossy().into_owned(),
                    url: owned(item.url()),
                    received: 0,
                    total: item.total_bytes(),
                    done: false,
                    canceled: false,
                    time: store::now(),
                };
                browser::with(|s| s.downloads.push(download));
            }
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
            let id = item.id();
            let (complete, canceled) = (item.is_complete() != 0, item.is_canceled() != 0);
            let first_time = browser::with(|s| {
                let Some(d) = s.downloads.iter_mut().find(|d| d.id == id) else { return false };
                let new = complete && !d.done;
                d.received = item.received_bytes();
                d.total = item.total_bytes();
                d.done = complete;
                d.canceled = canceled;
                // A Save dialog may have put it somewhere other than Downloads.
                let path = owned(item.full_path());
                if !path.is_empty() {
                    d.path = path;
                }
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

wrap_permission_handler! {
    struct OnyxPermissionHandler;

    impl PermissionHandler {
        /// A site wants notifications, your location, the clipboard...: Onyx asks (browser::ask_permission).
        fn on_show_permission_prompt(
            &self,
            browser: Option<&mut Browser>,
            _prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(browser), Some(callback)) = (browser, callback) else { return 0 };
            let (origin, private, answer) = (text(requesting_origin), browser::is_private(browser), browser::PermissionAnswer::Prompt(callback.clone()));
            let id = browser.identifier();
            ui_task(move || browser::ask_permission(id, origin, requested_permissions, private, answer));
            1
        }

        /// A site wants the camera, the microphone or the screen.
        fn on_request_media_access_permission(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(browser), Some(callback)) = (browser, callback) else { return 0 };
            let (origin, private) = (text(requesting_origin), browser::is_private(browser));
            let answer = browser::PermissionAnswer::Media(callback.clone(), requested_permissions);
            let id = browser.identifier();
            ui_task(move || browser::ask_permission(id, origin, requested_permissions, private, answer));
            1
        }

        /// The page went away or withdrew the request.
        fn on_dismiss_permission_prompt(&self, _browser: Option<&mut Browser>, _prompt_id: u64, _result: PermissionRequestResult) {
            ui_task(browser::permission_dismissed);
        }
    }
}

wrap_context_menu_handler! {
    struct TpContextMenuHandler;

    impl ContextMenuHandler {
        fn on_before_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
        ) {
            let (Some(model), Some(params)) = (model, params) else { return };
            let add = |id, label: &str| model.add_item(id, Some(&CefString::from(label)));
            model.add_separator();
            if !owned(params.link_url()).is_empty() {
                add(MENU_LINK_TAB, "Open link in new tab");
                add(MENU_LINK_PRIVATE, "Open link in private tab");
                add(MENU_LINK_INSTANCE, "Open link in new instance");
                add(MENU_LINK_PANEL, "Open link in side panel");
                add(MENU_COPY_LINK, "Copy link address");
            }
            if params.media_type() == ContextMenuMediaType::IMAGE && owned(params.source_url()).starts_with("http") {
                add(MENU_IMAGE_TAB, "Open image in new tab");
            }
            let selection = owned(params.selection_text());
            if !selection.trim().is_empty() {
                let engine = browser::with(|s| s.search_engine());
                let short: String = selection.trim().chars().take(24).collect();
                let more = if selection.trim().chars().count() > 24 { "…" } else { "" };
                add(MENU_SEARCH, &format!("Search {} for “{short}{more}”", browser::search_name(&engine)));
                add(MENU_NOTE, "Add selection to notes");
            }
            add(MENU_INSPECT, "Inspect");
        }

        /// Onyx draws the menu itself (menus.rs), with icons and its own look.
        fn run_context_menu(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(browser), Some(params), Some(model), Some(callback)) = (browser, params, model, callback) else { return 0 };
            let items: Vec<menus::ContextItem> = (0..model.count())
                .filter(|i| model.is_visible_at(*i) != 0)
                .map(|i| match model.type_at(i) {
                    MenuItemType::SEPARATOR => menus::ContextItem::Separator,
                    MenuItemType::SUBMENU => menus::ContextItem::Skip,
                    _ => menus::ContextItem::Command {
                        id: model.command_id_at(i),
                        label: owned(model.label_at(i)),
                        enabled: model.is_enabled_at(i) != 0,
                    },
                })
                .collect();
            let point = Point { x: params.xcoord(), y: params.ycoord() };
            menus::show_context(browser, point, items, callback.clone()) as _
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
            let private = browser::is_private(browser);
            // Web links only: a page must not get file: or Onyx's own pages opened through the menu.
            let open = move |url: String, private: bool| {
                if url.starts_with("https://") || url.starts_with("http://") {
                    ui_task(move || browser::open_tab(&url, private, browser::after_active(), false));
                }
            };
            match command_id {
                MENU_INSPECT => browser::show_dev_tools(browser, Some(Point { x: params.xcoord(), y: params.ycoord() })),
                MENU_LINK_TAB => open(owned(params.link_url()), private),
                MENU_LINK_PRIVATE => open(owned(params.link_url()), true),
                MENU_LINK_INSTANCE => {
                    let link = owned(params.link_url());
                    ui_task(move || browser::command(&format!("new-instance {link}"), None));
                }
                MENU_LINK_PANEL => {
                    let link = owned(params.link_url());
                    ui_task(move || browser::command(&format!("panel {link}"), None));
                }
                MENU_IMAGE_TAB => open(owned(params.source_url()), private),
                MENU_COPY_LINK => {
                    // CEF has no clipboard call: copy through a hidden field in Onyx's toolbar.
                    let link = owned(params.link_url());
                    ui_task(move || browser::copy_text(&link));
                }
                MENU_NOTE => {
                    let note = serde_json::json!({ "text": owned(params.selection_text()).trim(), "url": owned(params.page_url()) }).to_string();
                    ui_task(move || browser::add_note(&note));
                }
                MENU_SEARCH => {
                    let engine = browser::with(|s| s.search_engine());
                    let url = browser::search_url(&engine, owned(params.selection_text()).trim());
                    ui_task(move || browser::open_tab(&url, private, browser::after_active(), true));
                }
                _ => return 0,
            }
            1
        }
    }
}

wrap_find_handler! {
    struct OnyxFindHandler;

    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            _final_update: ::std::os::raw::c_int,
        ) {
            browser::find_result(active_match_ordinal, count);
        }
    }
}

// ---------- Views delegates ----------

wrap_browser_view_delegate! {
// `menu`: the menu view, which closes when focus goes anywhere else.
    pub struct OnyxBrowserViewDelegate {
        devtools: bool,
        menu: bool,
    }

    impl ViewDelegate {
        fn on_blur(&self, _view: Option<&mut View>) {
            if self.menu {
                ui_task(browser::menu_lost_focus);
            }
        }
    }

    impl BrowserViewDelegate {
        fn on_popup_browser_view_created(
            &self,
            browser_view: Option<&mut BrowserView>,
            popup_browser_view: Option<&mut BrowserView>,
            is_devtools: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let Some(popup) = popup_browser_view.cloned() else { return 0 };
            let kind = browser::with(|s| std::mem::take(&mut s.popup));
            if is_devtools != 0 || kind == browser::Popup::Window {
                window_create_top_level(Some(&mut PopupWindowDelegate::new(popup, is_devtools != 0)));
                return 1;
            }
            // New tabs from a page open right after it, in its (private or normal) session.
            let opener = browser_view.and_then(|v| v.browser());
            let opener_tab = opener.as_ref().and_then(browser::tab_id);
            let (private, position) = browser::with(|s| {
                let i = s.tabs.iter().position(|t| Some(t.id) == opener_tab);
                (i.is_some_and(|i| s.tabs[i].private), i.map(|i| i + 1))
            });
            browser::add_tab_view(popup, "", private, position, kind == browser::Popup::ForegroundTab);
            1
        }

        fn delegate_for_popup_browser_view(
            &self,
            _browser_view: Option<&mut BrowserView>,
            _settings: Option<&BrowserSettings>,
            _client: Option<&mut Client>,
            is_devtools: ::std::os::raw::c_int,
        ) -> Option<BrowserViewDelegate> {
            Some(OnyxBrowserViewDelegate::new(is_devtools != 0, false))
        }

        fn browser_runtime_style(&self) -> RuntimeStyle {
            // Onyx draws all browser UI itself; CEF only supports DevTools in Chrome style.
            if self.devtools { RuntimeStyle::CHROME } else { RuntimeStyle::ALLOY }
        }
    }
}

wrap_window_delegate! {
    pub struct MainWindowDelegate {}

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            let saved = store::load::<store::WindowSize>("window.json").filter(|w| w.width >= 400 && w.height >= 300);
            saved.map(|w| Size { width: w.width, height: w.height }).unwrap_or(Size { width: 1280, height: 820 })
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(window) = window {
                browser::build_window(window);
            }
        }

        fn initial_show_state(&self, _window: Option<&mut Window>) -> ShowState {
            let maximized = store::load::<store::WindowSize>("window.json").is_some_and(|w| w.maximized);
            if maximized { ShowState::MAXIMIZED } else { ShowState::NORMAL }
        }

        fn on_window_bounds_changed(&self, _window: Option<&mut Window>, _new_bounds: Option<&Rect>) {
            browser::render(); // updates the maximize/restore button
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            1 // Onyx's toolbar is the title bar
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
        fn can_maximize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
        fn can_minimize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }

        fn can_close(&self, window: Option<&mut Window>) -> ::std::os::raw::c_int {
            if !browser::confirm_close() {
                return 0; // "Close all tabs?" is showing; its button closes the window again
            }
            if let Some(window) = window.filter(|_| !browser::with(|s| s.closing)) {
                save_window_size(window);
            }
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
            window.set_title(Some(&CefString::from(if self.devtools { "Onyx DevTools".to_string() } else { crate::app::window_title() }.as_str())));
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

// A panel with a set height (toolbar) or width (sidebar, side panel), which can change.
wrap_panel_delegate! {
    pub struct SizedPanel {
        size: &'static AtomicI32,
        vertical: bool,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            // 1, not 0: CEF ignores an "empty" size. The layout stretches the other side anyway.
            let size = self.size.load(Ordering::Relaxed);
            if self.vertical { Size { width: size, height: 1 } } else { Size { width: 1, height: size } }
        }
    }

    impl PanelDelegate {}
}

/// Keeps the site's icon for the new tab page, sidebar and bookmarks bar (normal tabs only).
/// Remembers the window's size for next time (the normal size, not the maximized one).
pub fn save_window_size(window: &Window) {
    let mut size = store::load::<store::WindowSize>("window.json").unwrap_or_default();
    size.maximized = window.is_maximized() != 0;
    if !size.maximized && !browser::with(|s| s.fullscreen) {
        let bounds = window.bounds();
        (size.width, size.height) = (bounds.width, bounds.height);
    }
    store::save("window.json", &size);
}

fn save_icon(browser: &Browser, icon_url: &str) {
    if !icon_url.starts_with("http") || browser::is_private(browser) || browser::tab_id(browser).is_none() {
        return;
    }
    let page = browser.main_frame().map(|f| owned(f.url())).unwrap_or_default();
    let Some(site) = store::site_of(&page).filter(|s| !store::has_real_icon(s)) else { return };
    if let Some(host) = browser.host() {
        host.download_image(Some(&CefString::from(icon_url)), 1, 64, 0, Some(&mut IconDownload::new(site, None)));
    }
}

/// Sites on Onyx's pages that have no saved icon yet (bookmarks and history imported from
/// another browser, never opened in Onyx): fetch each one's /favicon.ico once per run, then send
/// `page` its icons again. Only contacts sites the user bookmarked or visited.
pub fn fetch_icons(page: &Browser, sites: &str) {
    thread_local! {
        static TRIED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    }
    let Some(host) = page.host().filter(|_| !browser::is_private(page)) else { return };
    let missing: Vec<String> = sites
        .split(',')
        // Not sites marked "Forget me": the request could leave a cookie behind.
        .filter(|s| icon_site(s) && !store::has_icon(s) && !browser::forgets(s))
        .filter(|s| TRIED.with(|t| t.borrow_mut().insert(s.to_string())))
        .take(60)
        .map(String::from)
        .collect();
    if missing.is_empty() {
        return;
    }
    let batch = IconBatch { left: Arc::new(AtomicUsize::new(missing.len())), page: page.clone(), sites: sites.to_string() };
    for site in missing {
        let url = CefString::from(format!("https://{site}/favicon.ico").as_str());
        host.download_image(Some(&url), 1, 64, 0, Some(&mut IconDownload::new(site, Some(batch.clone()))));
    }
}

/// A host name, so a page can't make Onyx fetch anything else.
fn icon_site(site: &str) -> bool {
    site.len() <= 253 && site.contains('.') && !site.starts_with(['.', '-']) && site.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

#[derive(Clone)]
struct IconBatch {
    left: Arc<AtomicUsize>,
    page: Browser,
    sites: String,
}

wrap_download_image_callback! {
    struct IconDownload {
        site: String,
        batch: Option<IconBatch>,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _image_url: Option<&CefString>, _http_status_code: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let (mut width, mut height) = (0, 0);
            let mut saved = false;
            if let Some(png) = image.and_then(|i| i.as_png(1.0, 1, Some(&mut width), Some(&mut height))) {
                let mut bytes = vec![0u8; png.size()];
                if png.size() > 0 && png.size() < 200_000 && png.data(Some(&mut bytes), 0) == bytes.len() {
                    store::set_icon(&self.site, &bytes);
                    saved = true;
                }
            }
            // A bookmarked site without /favicon.ico: remember that, so it isn't asked every start
            // (it gets its real icon once it's visited).
            if !saved && self.batch.is_some() {
                store::set_no_icon(&self.site);
            }
            if let Some(batch) = &self.batch {
                if batch.left.fetch_sub(1, Ordering::SeqCst) == 1 {
                    browser::send_icons(&batch.page, &batch.sites);
                }
            }
        }
    }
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
    let code = format!("window.__onyxShields && window.__onyxShields({css});");
    frame.execute_java_script(Some(&CefString::from(code.as_str())), Some(&CefString::from(url.as_str())), 0);
}

// shortcut: reads the list through CEF's C API because cef 158.1's CefStringList clone/iter
// copies the opaque handle and returns nothing for borrowed lists; drop once cef-rs fixes it.
fn first_string(list: &mut CefStringList) -> Option<String> {
    strings(list).into_iter().next()
}

pub fn strings(list: &mut CefStringList) -> Vec<String> {
    let raw: *mut sys::_cef_string_list_t = list.into();
    if raw.is_null() {
        return vec![];
    }
    (0..unsafe { sys::cef_string_list_size(raw) })
        .filter_map(|i| {
            let mut value: sys::cef_string_t = unsafe { std::mem::zeroed() };
            if unsafe { sys::cef_string_list_value(raw, i, &mut value) } == 0 {
                return None;
            }
            let text = CefString::from(&value as *const sys::cef_string_t).to_string();
            unsafe { sys::cef_string_utf16_clear(&mut value) };
            Some(text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risky_downloads_and_floods() {
        assert!(risky_download("setup.EXE") && risky_download("version.dll") && risky_download("page.html") && risky_download("x.svg"));
        assert!(!risky_download("photo.jpg") && !risky_download("report.pdf") && !risky_download("archive.zip"));
        let t = std::time::Instant::now();
        assert!((0..5).all(|_| download_allowed(4242, t)));
        assert!(!download_allowed(4242, t));
        assert!(download_allowed(4243, t), "other pages are not affected");
        assert!(download_allowed(4242, t + std::time::Duration::from_secs(31)));
    }

    #[test]
    fn local_files_that_run_scripts_stay_closed() {
        assert!(icon_site("github.com") && icon_site("sub.example-site.co.uk"));
        assert!(!icon_site("evil.com/x") && !icon_site("a.com:8080") && !icon_site("localhost") && !icon_site("-x.com"));
        assert!(blocked_local_file("file:///C:/Users/a/Downloads/evil.html"));
        assert!(blocked_local_file("file:///C:/Users/a/Downloads/evil.html?x.pdf"));
        assert!(blocked_local_file("FILE:///tmp/x.svg"));
        assert!(!blocked_local_file("file:///C:/Users/a/Downloads/report.pdf"));
        assert!(!blocked_local_file("https://example.com/a.html"));
    }

    #[test]
    fn downloads_never_overwrite() {
        let dir = std::env::temp_dir().join("onyx-unique-path-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("file.zip"), b"x").unwrap();
        assert_eq!(unique_path(&dir, "file.zip"), dir.join("file (1).zip"));
        assert_eq!(unique_path(&dir, "other.zip"), dir.join("other.zip"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
