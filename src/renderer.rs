//! Runs in Onyx's page (renderer) processes: scripts that must start before a page's own scripts.
//! Settings arrive from the browser process: with each new tab (extra_info) and when they change
//! (the "onyx-config" process message). Each copy carries a version: CEF hands a tab's original
//! extra_info to the page process again on later navigations, and that old copy must not win.

use crate::shields::{self, Config};
use cef::*;
use std::sync::Mutex;

const YOUTUBE_JS: &str = include_str!("youtube.js");
const AUDIO_JS: &str = include_str!("audio.js");
const LOGIN_JS: &str = include_str!("login.js");
const PAGE_JS: &str = include_str!("page.js");
const FINGERPRINT_JS: &str = include_str!("fingerprint.js");
/// Tabs open dark (no white flash), so a page that sets no background of its own and doesn't ask
/// for dark gets the white every browser gives it, instead of black text on Onyx's dark.
const DEFAULT_BACKGROUND_JS: &str = "document.addEventListener('DOMContentLoaded', () => {
  const clear = (el) => !el || getComputedStyle(el).backgroundColor === 'rgba(0, 0, 0, 0)';
  const root = document.documentElement;
  if (root && clear(root) && clear(document.body) && !getComputedStyle(root).colorScheme.includes('dark')) root.style.setProperty('background-color', 'Canvas');
}, { once: true });";
/// Renderer -> browser: a command from one of Onyx's own pages (window.onyxNative(line)).
pub const COMMAND_MESSAGE: &str = "onyx-command";
/// Renderer -> browser: login.js saw a login ("submit", "done" or "focus", then strings).
pub const LOGIN_MESSAGE: &str = "onyx-login";
/// Renderer -> browser: a frame started (true) or stopped (false) making sound.
pub const AUDIO_MESSAGE: &str = "onyx-audio";
const GPC_JS: &str = "Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true, enumerable: true });";
pub const CONFIG_MESSAGE: &str = "onyx-config";

static CONFIG: Mutex<Option<(Config, i32)>> = Mutex::new(None);

/// Settings as a dictionary, for new tabs (extra_info) and process messages.
pub fn to_dictionary(config: &Config) -> Option<DictionaryValue> {
    let dict = dictionary_value_create()?;
    dict.set_bool(Some(&CefString::from("gpc")), config.gpc as i32);
    dict.set_bool(Some(&CefString::from("youtube")), config.youtube as i32);
    dict.set_string(Some(&CefString::from("off")), Some(&CefString::from(config.off.join(",").as_str())));
    dict.set_bool(Some(&CefString::from("fingerprint")), config.fingerprint as i32);
    dict.set_string(Some(&CefString::from("fpOff")), Some(&CefString::from(config.fp_off.join(",").as_str())));
    dict.set_int(Some(&CefString::from("seed")), config.seed as i32);
    let version = shields::CONFIG_VERSION.load(std::sync::atomic::Ordering::Relaxed);
    dict.set_int(Some(&CefString::from("version")), version as i32);
    Some(dict)
}

fn from_dictionary(dict: &DictionaryValue) -> (Config, i32) {
    let list = |key: &str| -> Vec<String> {
        let text = CefString::from(&dict.string(Some(&CefString::from(key)))).to_string();
        text.split(',').filter(|s| !s.is_empty()).map(String::from).collect()
    };
    let config = Config {
        off: list("off"),
        gpc: dict.bool(Some(&CefString::from("gpc"))) != 0,
        youtube: dict.bool(Some(&CefString::from("youtube"))) != 0,
        strip: false, // network side only
        fingerprint: dict.bool(Some(&CefString::from("fingerprint"))) != 0,
        fp_off: list("fpOff"),
        seed: dict.int(Some(&CefString::from("seed"))) as u32,
    };
    (config, dict.int(Some(&CefString::from("version"))))
}

/// Keeps the newest settings this process has seen.
fn set((config, version): (Config, i32)) {
    if let Ok(mut current) = CONFIG.lock() {
        if current.as_ref().is_none_or(|(_, v)| version >= *v) {
            *current = Some((config, version));
        }
    }
}

/// Scripts for a page that is about to run its own code.
/// `inherited`: an about:blank or srcdoc frame, which runs as the page that made it (`url`). It
/// gets the same fingerprinting protection, or a page could read clean values through it.
pub fn page_start_script(url: &str, config: &Config, inherited: bool) -> Option<String> {
    let host = shields::host_of(url)?;
    if config.off.contains(&shields::registrable_domain(&host)) {
        return None;
    }
    let mut code = String::new();
    if config.farbles(&host) {
        // In a block, so ONYX_SEED never becomes one of the page's globals.
        code.push_str(&format!("{{ const ONYX_SEED = {};\n{FINGERPRINT_JS}\n}}\n", config.seed_for(&host)));
    }
    if config.gpc {
        code.push_str(GPC_JS);
    }
    // Embedded players (other sites' iframes) included.
    if !inherited && config.youtube && ["youtube.com", "youtube-nocookie.com"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}"))) {
        code.push_str(YOUTUBE_JS);
    }
    (!code.is_empty()).then_some(code)
}

fn send_audio(frame: &Frame, audible: bool) {
    let Some(mut message) = process_message_create(Some(&CefString::from(AUDIO_MESSAGE))) else { return };
    if let Some(args) = message.argument_list() {
        args.set_bool(0, audible as i32);
    }
    frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

// window.__onyxAudio(bool): audio.js takes it and removes it before the page's scripts run.
wrap_v8_handler! {
    struct AudioReport;

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let audible = arguments.and_then(|a| a.first().cloned().flatten()).is_some_and(|v| v.bool_value() != 0);
            if let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) {
                send_audio(&frame, audible);
            }
            1
        }
    }
}

fn add_audio_report(context: &V8Context, url: &str) {
    let name = CefString::from("__onyxAudio");
    let (Some(global), Some(mut function)) = (context.global(), v8_value_create_function(Some(&name), Some(&mut AudioReport::new()))) else { return };
    global.set_value_bykey(Some(&name), Some(&mut function), V8Propertyattribute::default());
    let (mut result, mut error) = (None, None);
    context.eval(Some(&CefString::from(AUDIO_JS)), Some(&CefString::from(url)), 0, Some(&mut result), Some(&mut error));
}

// window.__onyxLogin(kind, ...strings): login.js takes it and removes it before the page's scripts run.
wrap_v8_handler! {
    struct LoginReport;

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) else { return 1 };
            let Some(mut message) = process_message_create(Some(&CefString::from(LOGIN_MESSAGE))) else { return 1 };
            if let Some(list) = message.argument_list() {
                for (i, value) in arguments.unwrap_or_default().iter().take(5).enumerate() {
                    let text = value.as_ref().filter(|v| v.is_string() != 0).map(|v| CefString::from(&v.string_value()).to_string()).unwrap_or_default();
                    list.set_string(i, Some(&CefString::from(text.as_str())));
                }
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            1
        }
    }
}

// window.onyxNative(line): how Onyx's own pages send commands. Only main frames showing a local
// file get it; the browser then checks that the sending frame is one of Onyx's pages.
wrap_v8_handler! {
    struct CommandReport;

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) else { return 1 };
            let line = arguments.and_then(|a| a.first().cloned().flatten()).filter(|v| v.is_string() != 0).map(|v| CefString::from(&v.string_value()).to_string());
            let (Some(line), Some(mut message)) = (line, process_message_create(Some(&CefString::from(COMMAND_MESSAGE)))) else { return 1 };
            if let Some(list) = message.argument_list() {
                list.set_string(0, Some(&CefString::from(line.as_str())));
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            1
        }
    }
}

fn add_command_function(context: &V8Context) {
    let name = CefString::from("onyxNative");
    let (Some(global), Some(mut function)) = (context.global(), v8_value_create_function(Some(&name), Some(&mut CommandReport::new()))) else { return };
    global.set_value_bykey(Some(&name), Some(&mut function), V8Propertyattribute::default());
}

fn add_login_report(context: &V8Context, url: &str) {
    let name = CefString::from("__onyxLogin");
    let (Some(global), Some(mut function)) = (context.global(), v8_value_create_function(Some(&name), Some(&mut LoginReport::new()))) else { return };
    global.set_value_bykey(Some(&name), Some(&mut function), V8Propertyattribute::default());
    for code in [PAGE_JS, LOGIN_JS] {
        let (mut result, mut error) = (None, None);
        context.eval(Some(&CefString::from(code)), Some(&CefString::from(url)), 0, Some(&mut result), Some(&mut error));
    }
}

wrap_render_process_handler! {
    pub struct OnyxRenderer;

    impl RenderProcessHandler {
        fn on_browser_created(&self, _browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            if let Some(dict) = extra_info.filter(|d| d.has_key(Some(&CefString::from("off"))) != 0) {
                set(from_dictionary(dict));
            }
        }

        fn on_context_created(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(frame), Some(context)) = (frame, context) else { return };
            let url = CefString::from(&frame.url()).to_string();
            if frame.is_main() != 0 && url.starts_with("file://") {
                add_command_function(context);
            }
            if frame.is_main() != 0 && (is_web(&url) || url.starts_with("file://")) {
                let (mut result, mut error) = (None, None);
                context.eval(Some(&CefString::from(DEFAULT_BACKGROUND_JS)), Some(&CefString::from(url.as_str())), 0, Some(&mut result), Some(&mut error));
            }
            if is_web(&url) {
                add_audio_report(context, &url);
                add_login_report(context, &url);
            }
            let config = CONFIG.lock().ok().and_then(|c| c.as_ref().map(|(c, _)| c.clone())).unwrap_or_else(shields::config);
            // about:blank, srcdoc and data: frames run as the page that made them; a blob: names its page.
            // shortcut: workers (OffscreenCanvas) get no page-start script, CEF has no hook for them.
            // shortcut: an about:blank popup read by its opener isn't covered, the opener's address isn't known here.
            let blob_page = url.strip_prefix("blob:").filter(|inner| is_web(inner));
            let inherited = !is_web(&url) && blob_page.is_none() && (url.is_empty() || ["about:", "data:", "blob:"].iter().any(|s| url.starts_with(s)));
            let page_url = if inherited {
                // The nearest ancestor that is a web page (frames like these can be nested).
                let mut ancestor = frame.parent();
                while let Some(parent) = ancestor.take() {
                    let parent_url = CefString::from(&parent.url()).to_string();
                    if is_web(&parent_url) {
                        ancestor = Some(parent);
                        break;
                    }
                    ancestor = parent.parent();
                }
                let page = ancestor.or_else(|| browser.as_ref().and_then(|b| b.main_frame()));
                page.map(|p| CefString::from(&p.url()).to_string()).unwrap_or_default()
            } else {
                blob_page.unwrap_or(&url).to_string()
            };
            let Some(code) = page_start_script(&page_url, &config, inherited) else { return };
            let (mut result, mut error) = (None, None);
            context.eval(Some(&CefString::from(code.as_str())), Some(&CefString::from(url.as_str())), 0, Some(&mut result), Some(&mut error));
        }

        fn on_context_released(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _context: Option<&mut V8Context>) {
            // The page is gone: so is its sound.
            if let Some(frame) = frame.filter(|f| is_web(&CefString::from(&f.url()).to_string())) {
                send_audio(frame, false);
            }
        }

        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let Some(message) = message else { return 0 };
            if CefString::from(&message.name()).to_string() != CONFIG_MESSAGE {
                return 0;
            }
            if let Some(dict) = message.argument_list().and_then(|args| args.dictionary(0)) {
                set(from_dictionary(&dict));
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprinting_protection_per_site() {
        let on = Config { off: vec![], gpc: false, strip: true, youtube: false, fingerprint: true, fp_off: vec![], seed: 7 };
        let page = page_start_script("https://www.example.com/", &on, false).unwrap();
        assert!(page.starts_with("{ const ONYX_SEED = ") && page.contains("farblePixels"));
        // The same site (any subdomain) shares a seed; other sites and other sessions don't.
        assert_eq!(on.seed_for("www.example.com"), on.seed_for("shop.example.com"));
        assert_ne!(on.seed_for("example.com"), on.seed_for("example.org"));
        assert_ne!(on.seed_for("example.com"), Config { seed: 8, ..on.clone() }.seed_for("example.com"));
        // about:blank frames get it too, but not YouTube's ad script.
        assert!(page_start_script("https://www.youtube.com/", &Config { youtube: true, ..on.clone() }, true).unwrap().contains("farblePixels"));
        assert!(!page_start_script("https://www.youtube.com/", &Config { youtube: true, ..on.clone() }, true).unwrap().contains("adPlacements"));
        assert!(page_start_script("https://example.com/", &Config { fp_off: vec!["example.com".into()], ..on.clone() }, false).is_none());
        assert!(page_start_script("https://example.com/", &Config { fingerprint: false, ..on.clone() }, false).is_none());
    }

    #[test]
    fn page_scripts_follow_settings() {
        let on = Config { off: vec![], gpc: true, strip: true, youtube: true, fingerprint: true, fp_off: vec![], seed: 7 };
        let yt = page_start_script("https://www.youtube.com/watch?v=x", &on, false).unwrap();
        assert!(yt.contains("globalPrivacyControl") && yt.contains("adPlacements"));
        assert!(page_start_script("https://www.youtube-nocookie.com/embed/x", &on, false).unwrap().contains("adPlacements"));
        assert!(!page_start_script("https://example.com/", &on, false).unwrap().contains("adPlacements"));
        assert!(!page_start_script("https://notyoutube.com/", &on, false).unwrap().contains("adPlacements"));
        let off = Config { off: vec!["youtube.com".into()], ..on.clone() };
        assert!(page_start_script("https://m.youtube.com/", &off, false).is_none());
        assert!(page_start_script("file:///C:/onyx/ui/newtab.html", &on, false).is_none());
    }
}
