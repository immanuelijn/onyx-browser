//! The Android app's core: Brave's adblock engine with EasyList, plus Onyx's own address handling
//! (src/links.rs, shared with the desktop browser). Kotlin calls it through Core.kt.
//!
//! Only lists that may ship in app stores are used here: EasyList, EasyPrivacy (CC BY-SA 3.0) and
//! the EasyList Cookie List (CC BY 3.0). uBlock Origin's lists are GPL-only, so they stay out.

#[path = "../../../src/links.rs"]
pub mod links;

use adblock::{Engine, lists::{FilterSet, ParseOptions}, request::Request};
use std::sync::OnceLock;

static ENGINE: OnceLock<Engine> = OnceLock::new();

pub fn load(lists: [String; 3]) {
    let mut filters = FilterSet::new(false);
    for list in lists {
        filters.add_filter_list(list, ParseOptions::default());
    }
    let _ = ENGINE.set(Engine::new_with_filter_set(filters));
}

/// Should this request be blocked? The first requests wait for the lists instead of slipping through.
pub fn blocks(url: &str, page: &str, kind: &str) -> bool {
    let engine = ENGINE.wait();
    Request::new(url, page, kind, "GET").is_ok_and(|r| engine.check_network_request(&r).should_block())
}

/// One CSS rule per selector: a single invalid selector would void a combined rule.
fn hide_css<'a>(selectors: impl IntoIterator<Item = &'a String>) -> String {
    selectors.into_iter().map(|s| format!("{s}{{display:none!important}}\n")).collect()
}

/// CSS hiding what the lists name for this page, then (given the class and id names the page
/// uses, as `{"c":[..],"i":[..]}`) the ads that generic rules match.
pub fn css(page: &str, names: Option<&str>) -> String {
    let resources = ENGINE.wait().url_cosmetic_resources(page);
    let Some(names) = names else { return hide_css(&resources.hide_selectors) };
    if resources.generichide {
        return String::new();
    }
    let names: serde_json::Value = serde_json::from_str(names).unwrap_or_default();
    let list = |key: &str| -> Vec<String> {
        names[key].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
    };
    hide_css(&ENGINE.wait().hidden_class_id_selectors(list("c"), list("i"), &resources.exceptions))
}

mod android {
    use super::*;
    use jni::{JNIEnv, objects::{JClass, JString}, sys::{jboolean, jstring}};

    fn text(env: &mut JNIEnv, s: &JString) -> Option<String> {
        if s.is_null() { None } else { env.get_string(s).ok().map(Into::into) }
    }

    fn give(env: &JNIEnv, s: Option<String>) -> jstring {
        s.and_then(|s| env.new_string(s).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_io_github_immanuelijn_onyx_Core_load(mut env: JNIEnv, _: JClass, a: JString, b: JString, c: JString) {
        load([&a, &b, &c].map(|s| text(&mut env, s).unwrap_or_default()));
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_io_github_immanuelijn_onyx_Core_blocks(mut env: JNIEnv, _: JClass, url: JString, page: JString, kind: JString) -> jboolean {
        let [url, page, kind] = [&url, &page, &kind].map(|s| text(&mut env, s).unwrap_or_default());
        blocks(&url, &page, &kind).into()
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_io_github_immanuelijn_onyx_Core_css(mut env: JNIEnv, _: JClass, page: JString, names: JString) -> jstring {
        let (page, names) = (text(&mut env, &page).unwrap_or_default(), text(&mut env, &names));
        give(&env, Some(css(&page, names.as_deref())))
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_io_github_immanuelijn_onyx_Core_address(mut env: JNIEnv, _: JClass, typed: JString, engine: JString) -> jstring {
        let (typed, engine) = (text(&mut env, &typed).unwrap_or_default(), text(&mut env, &engine).unwrap_or_default());
        give(&env, Some(links::typed_url(&typed, &engine)))
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_io_github_immanuelijn_onyx_Core_clean(mut env: JNIEnv, _: JClass, url: JString) -> jstring {
        let url = text(&mut env, &url).unwrap_or_default();
        give(&env, links::strip_tracking(&url))
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_io_github_immanuelijn_onyx_Core_site(mut env: JNIEnv, _: JClass, url: JString) -> jstring {
        let url = text(&mut env, &url).unwrap_or_default();
        give(&env, links::host_of(&url).map(|h| links::registrable_domain(&h)))
    }

    #[unsafe(no_mangle)]
    extern "system" fn Java_io_github_immanuelijn_onyx_Core_imitates(mut env: JNIEnv, _: JClass, url: JString) -> jstring {
        let url = text(&mut env, &url).unwrap_or_default();
        give(&env, links::host_of(&url).and_then(|h| links::find_lookalike(&h)).map(String::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_ads_and_trackers_but_not_pages() {
        let read = |p: &str| std::fs::read_to_string(format!("{}/../{p}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        load([read("../ui/lists/easylist.txt"), read("../ui/lists/easyprivacy.txt"), read("lists/easylist-cookies.txt")]);
        let page = "https://example.com/";
        assert!(blocks("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", page, "script"));
        assert!(blocks("https://www.google-analytics.com/analytics.js", page, "script"));
        assert!(!blocks("https://example.com/app.js", page, "script"));
        assert!(css(page, Some(r#"{"c":["adsbygoogle-wrapper","article"],"i":[]}"#)).contains(".adsbygoogle-wrapper{display:none!important}"));
        assert!(!css(page, Some("not json")).contains("article"));
    }

    #[test]
    fn typed_text_becomes_an_address_or_a_search() {
        assert_eq!(links::typed_url("example.com/a", "ddg"), "https://example.com/a");
        assert_eq!(links::typed_url("how to cook", "brave"), "https://search.brave.com/search?q=how%20to%20cook");
        assert!(!links::search_url("anything", "x").contains("google"));
    }
}
