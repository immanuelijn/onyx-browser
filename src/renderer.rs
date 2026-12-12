//! Runs in Onyx's page (renderer) processes: scripts that must start before a page's own scripts.
//! Settings arrive from the browser process: with each new tab (extra_info) and when they change
//! (the "onyx-config" process message). Each copy carries a version: CEF hands a tab's original
//! extra_info to the page process again on later navigations, and that old copy must not win.

use crate::shields::{self, Config};
use cef::*;
use std::sync::Mutex;

const YOUTUBE_JS: &str = include_str!("youtube.js");
const GPC_JS: &str = "Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', { get: () => true, configurable: true, enumerable: true });";
pub const CONFIG_MESSAGE: &str = "onyx-config";

static CONFIG: Mutex<Option<(Config, i32)>> = Mutex::new(None);

/// Settings as a dictionary, for new tabs (extra_info) and process messages.
pub fn to_dictionary(config: &Config) -> Option<DictionaryValue> {
    let dict = dictionary_value_create()?;
    dict.set_bool(Some(&CefString::from("gpc")), config.gpc as i32);
    dict.set_bool(Some(&CefString::from("youtube")), config.youtube as i32);
    dict.set_string(Some(&CefString::from("off")), Some(&CefString::from(config.off.join(",").as_str())));
    let version = shields::CONFIG_VERSION.load(std::sync::atomic::Ordering::Relaxed);
    dict.set_int(Some(&CefString::from("version")), version as i32);
    Some(dict)
}

fn from_dictionary(dict: &DictionaryValue) -> (Config, i32) {
    let off = CefString::from(&dict.string(Some(&CefString::from("off")))).to_string();
    let config = Config {
        off: off.split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
        gpc: dict.bool(Some(&CefString::from("gpc"))) != 0,
        youtube: dict.bool(Some(&CefString::from("youtube"))) != 0,
        strip: false, // network side only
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
pub fn page_start_script(url: &str, config: &Config) -> Option<String> {
    let host = shields::host_of(url)?;
    if config.off.contains(&shields::registrable_domain(&host)) {
        return None;
    }
    let mut code = String::new();
    if config.gpc {
        code.push_str(GPC_JS);
    }
    // Embedded players (other sites' iframes) included.
    if config.youtube && ["youtube.com", "youtube-nocookie.com"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}"))) {
        code.push_str(YOUTUBE_JS);
    }
    (!code.is_empty()).then_some(code)
}

wrap_render_process_handler! {
    pub struct OnyxRenderer;

    impl RenderProcessHandler {
        fn on_browser_created(&self, _browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            if let Some(dict) = extra_info.filter(|d| d.has_key(Some(&CefString::from("off"))) != 0) {
                set(from_dictionary(dict));
            }
        }

        fn on_context_created(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(frame), Some(context)) = (frame, context) else { return };
            let url = CefString::from(&frame.url()).to_string();
            let config = CONFIG.lock().ok().and_then(|c| c.as_ref().map(|(c, _)| c.clone())).unwrap_or_else(shields::config);
            let Some(code) = page_start_script(&url, &config) else { return };
            let (mut result, mut error) = (None, None);
            context.eval(Some(&CefString::from(code.as_str())), Some(&CefString::from(url.as_str())), 0, Some(&mut result), Some(&mut error));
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
    fn page_scripts_follow_settings() {
        let on = Config { off: vec![], gpc: true, strip: true, youtube: true };
        let yt = page_start_script("https://www.youtube.com/watch?v=x", &on).unwrap();
        assert!(yt.contains("globalPrivacyControl") && yt.contains("adPlacements"));
        assert!(page_start_script("https://www.youtube-nocookie.com/embed/x", &on).unwrap().contains("adPlacements"));
        assert!(!page_start_script("https://example.com/", &on).unwrap().contains("adPlacements"));
        assert!(!page_start_script("https://notyoutube.com/", &on).unwrap().contains("adPlacements"));
        let off = Config { off: vec!["youtube.com".into()], ..on.clone() };
        assert!(page_start_script("https://m.youtube.com/", &off).is_none());
        assert!(page_start_script("file:///C:/onyx/ui/newtab.html", &on).is_none());
    }
}
