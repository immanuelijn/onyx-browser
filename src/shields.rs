//! Onyx Shields: ad/tracker blocking (Brave's adblock-rust), link cleaning, per-site settings
//! and fake-site (lookalike) detection.

use adblock::{
    Engine,
    lists::{FilterSet, ParseOptions},
    request::Request,
    resources::{PermissionMask, Resource},
};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, OnceLock, RwLock, atomic::{AtomicU64, Ordering}},
};

static ENGINE: OnceLock<Engine> = OnceLock::new();

/// Settings the network and renderer threads need. Set from the user's preferences.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Sites (registrable domains) where the user turned Shields off.
    pub off: Vec<String>,
    /// Send Global Privacy Control ("do not sell or share my data").
    pub gpc: bool,
    /// Remove tracking parameters (utm_*, fbclid, ...) from links.
    pub strip: bool,
    /// Block YouTube's video ads.
    pub youtube: bool,
}

static CONFIG: RwLock<Config> = RwLock::new(Config { off: Vec::new(), gpc: true, strip: true, youtube: true });
/// Goes up with every change, so page processes can tell new settings from old copies.
pub static CONFIG_VERSION: AtomicU64 = AtomicU64::new(1);

pub fn set_config(config: Config) {
    if let Ok(mut c) = CONFIG.write() {
        *c = config;
        CONFIG_VERSION.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn config() -> Config {
    CONFIG.read().map(|c| c.clone()).unwrap_or_else(|e| e.into_inner().clone())
}

/// Host of an http(s) URL, lowercased.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Shields are on for this page unless the user turned them off for its site.
pub fn enabled_for(page_url: &str) -> bool {
    let Some(host) = host_of(page_url) else { return true };
    let domain = registrable_domain(&host);
    CONFIG.read().map(|c| !c.off.contains(&domain)).unwrap_or(true)
}

/// Global Privacy Control header for requests from this page.
pub fn sends_gpc(page_url: &str) -> bool {
    CONFIG.read().is_ok_and(|c| c.gpc) && enabled_for(page_url)
}

/// Clean tracking parameters out of this address.
pub fn strips_links(url: &str) -> bool {
    CONFIG.read().is_ok_and(|c| c.strip) && enabled_for(url)
}

// ---------- Counting ----------

/// Ads and trackers blocked, all time (saved in the profile).
pub static TOTAL_BLOCKED: AtomicU64 = AtomicU64::new(0);
static PAGE_BLOCKED: Mutex<Option<HashMap<i32, u32>>> = Mutex::new(None);

/// Counts a blocked request for a tab (by CEF browser id).
pub fn count_block(browser_id: i32) {
    TOTAL_BLOCKED.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut map) = PAGE_BLOCKED.lock() {
        *map.get_or_insert_with(HashMap::new).entry(browser_id).or_default() += 1;
    }
}

/// Blocked on the page currently open in this tab.
pub fn blocked_on_page(browser_id: i32) -> u32 {
    PAGE_BLOCKED.lock().ok().and_then(|m| m.as_ref()?.get(&browser_id).copied()).unwrap_or(0)
}

/// A tab opened a new page (or closed): start counting from zero.
pub fn reset_page(browser_id: i32) {
    if let Ok(mut map) = PAGE_BLOCKED.lock() {
        map.get_or_insert_with(HashMap::new).remove(&browser_id);
    }
}

// ---------- Link cleaning ----------

/// Parameters that only exist to track who clicked a link.
const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "mc_eid", "igshid", "yclid",
    "twclid", "ttclid", "_hsenc", "_hsmi", "mkt_tok", "oly_enc_id", "oly_anon_id", "vero_id", "rb_clickid",
    "s_cid", "_openstat", "__s", "wickedid", "srsltid",
];

/// The URL without tracking parameters, or None if it has none.
pub fn strip_tracking(url: &str) -> Option<String> {
    let (base, rest) = url.split_once('?')?;
    if base.contains('#') {
        return None; // the "?" is inside the fragment
    }
    let (query, fragment) = match rest.split_once('#') {
        Some((q, f)) => (q, Some(f)),
        None => (rest, None),
    };
    let params: Vec<&str> = query.split('&').collect();
    let kept: Vec<&str> = params
        .iter()
        .copied()
        .filter(|p| {
            let name = p.split('=').next().unwrap_or_default().to_ascii_lowercase();
            !(name.starts_with("utm_") || TRACKING_PARAMS.contains(&name.as_str()))
        })
        .collect();
    if kept.len() == params.len() {
        return None;
    }
    let mut clean = base.to_string();
    if !kept.is_empty() {
        clean = format!("{clean}?{}", kept.join("&"));
    }
    if let Some(f) = fragment {
        clean = format!("{clean}#{f}");
    }
    Some(clean)
}

/// Loads the bundled filter lists. Runs once at startup on a background thread;
/// requests are let through until it finishes.
pub fn load_lists(dir: &Path) {
    let mut filters = FilterSet::new(false);
    // uBlock Origin's own lists may use its "trusted" scriptlets; EasyList's may not.
    let lists = [("easylist.txt", false), ("easyprivacy.txt", false), ("ubo.txt", true), ("cookies.txt", true)];
    for (name, trusted) in lists {
        match std::fs::read_to_string(dir.join(name)) {
            Ok(list) => {
                let permissions = if trusted { PermissionMask::from_bits(u8::MAX) } else { PermissionMask::default() };
                filters.add_filter_list(list, ParseOptions { permissions, ..Default::default() });
            }
            Err(e) => eprintln!("Onyx shields: cannot read {name}: {e}"),
        }
    }
    let mut engine = Engine::new_with_filter_set(filters);
    // Scriptlets: the small scripts behind ##+js(...) rules, e.g. against YouTube ads.
    match std::fs::read_to_string(dir.join("resources.json")).map(|json| serde_json::from_str::<Vec<Resource>>(&json)) {
        Ok(Ok(resources)) => engine.use_resources(resources),
        Ok(Err(e)) => eprintln!("Onyx shields: bad resources.json: {e}"),
        Err(e) => eprintln!("Onyx shields: cannot read resources.json: {e}"),
    }
    let _ = ENGINE.set(engine);
}

/// `kind` uses adblock's request type names (script, image, xhr, ...).
pub fn should_block(url: &str, source_url: &str, kind: &str) -> bool {
    let Some(engine) = ENGINE.get() else { return false };
    if !url.starts_with("http") || !enabled_for(source_url) {
        return false;
    }
    match Request::new(url, source_url, kind, "GET") {
        Ok(request) => engine.check_network_request(&request).should_block(),
        Err(_) => false,
    }
}

// ---------- Cosmetic filtering (hiding ads that come from the page itself) ----------

/// Console prefix the page script uses to send class and id names back for generic hiding.
pub const COSMETIC_PREFIX: &str = "onyx-cosmetic:";

/// One CSS rule per selector: a single invalid selector would void a combined rule.
fn hide_css<'a>(selectors: impl IntoIterator<Item = &'a String>) -> String {
    selectors.into_iter().map(|s| format!("{s}{{display:none!important}}\n")).collect()
}

/// Scripts to run when a page starts loading: (hiding styles + generic-hiding helper, scriptlets).
/// Returns None for non-web pages or before the lists have loaded.
pub fn page_scripts(url: &str, top_frame: bool) -> Option<(String, String)> {
    let engine = ENGINE.get()?;
    if !url.starts_with("http") || !enabled_for(url) {
        return None;
    }
    let resources = engine.url_cosmetic_resources(url);
    let css = serde_json::to_string(&hide_css(&resources.hide_selectors)).ok()?;
    let generic = top_frame && !resources.generichide;
    let setup = format!("(function () {{ {PAGE_JS} }})({css}, {generic}, {prefix});", prefix = serde_json::to_string(COSMETIC_PREFIX).ok()?);
    Some((setup, resources.injected_script))
}

/// CSS hiding the generic ad rules that match the class and id names a page uses.
pub fn generic_css(page_url: &str, classes: &[String], ids: &[String]) -> String {
    let Some(engine) = ENGINE.get() else { return String::new() };
    let resources = engine.url_cosmetic_resources(page_url);
    if resources.generichide {
        return String::new();
    }
    hide_css(&engine.hidden_class_id_selectors(classes, ids, &resources.exceptions))
}

/// Adds the hiding styles, then (top frame only) reports new class and id names as the page changes.
const PAGE_JS: &str = r#"
const [css, generic, prefix] = arguments;
if (window.__onyxShields) return;
window.__onyxShields = (text) => {
  if (!text) return;
  const style = document.createElement('style');
  style.textContent = text;
  (document.head || document.documentElement).appendChild(style);
};
window.__onyxShields(css);
if (!generic) return;
const seenClasses = new Set(), seenIds = new Set();
let newClasses = [], newIds = [], timer = 0;
const collect = (el) => {
  if (el.id && !seenIds.has(el.id)) { seenIds.add(el.id); newIds.push(el.id); }
  for (const c of el.classList || []) if (!seenClasses.has(c)) { seenClasses.add(c); newClasses.push(c); }
};
const flush = () => {
  timer = 0;
  if (!newClasses.length && !newIds.length) return;
  console.log(prefix + JSON.stringify({ c: newClasses.slice(0, 3000), i: newIds.slice(0, 3000) }));
  newClasses = []; newIds = [];
};
const scan = (root) => {
  if (root.nodeType !== 1) return;
  collect(root);
  for (const el of root.querySelectorAll('[class],[id]')) collect(el);
  if (!timer) timer = setTimeout(flush, 120);
};
const start = () => {
  scan(document.documentElement);
  new MutationObserver((records) => {
    for (const r of records) for (const n of r.addedNodes) scan(n);
  }).observe(document.documentElement, { childList: true, subtree: true });
};
if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
else start();
"#;

// ---------- Fake-site (lookalike) detection ----------

/// Sites people often get phished on.
pub const PROTECTED: &[&str] = &[
    "chatgpt.com", "openai.com", "claude.ai", "anthropic.com", "google.com", "youtube.com",
    "gmail.com", "microsoft.com", "outlook.com", "office.com", "live.com", "apple.com",
    "icloud.com", "amazon.com", "paypal.com", "discord.com", "steampowered.com",
    "steamcommunity.com", "epicgames.com", "roblox.com", "minecraft.net", "github.com",
    "netflix.com", "spotify.com", "facebook.com", "instagram.com", "whatsapp.com",
    "twitter.com", "x.com", "reddit.com", "twitch.tv", "tiktok.com", "linkedin.com",
    "ebay.com", "coinbase.com", "binance.com", "proton.me", "duckduckgo.com",
    "wikipedia.org", "dropbox.com", "telegram.org", "snapchat.com", "yahoo.com",
];

// shortcut: tiny public-suffix list, misses rarer two-part endings; swap in the full
// Public Suffix List if users see wrong warnings on such domains.
const TWO_PART_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "com.au", "co.jp", "com.br", "co.nz", "co.in", "com.mx", "com.tr",
];

pub fn registrable_domain(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let parts: Vec<&str> = host.split('.').collect();
    let last_two = parts[parts.len().saturating_sub(2)..].join(".");
    let n = if TWO_PART_SUFFIXES.contains(&last_two.as_str()) { 3 } else { 2 };
    parts[parts.len().saturating_sub(n)..].join(".")
}

/// Edit distance where swapping two neighbouring letters also counts as one edit.
fn edit_distance(a: &[u8], b: &[u8]) -> usize {
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// Returns the real site this host imitates, or None. Look-alike letters from other
/// alphabets arrive as punycode (xn--) and are left to Chromium's IDN spoof checks.
pub fn find_lookalike(host: &str) -> Option<&'static str> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let is_ip = host.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !host.contains('.') || is_ip || host.starts_with('[') {
        return None;
    }
    let domain = registrable_domain(&host);
    if PROTECTED.contains(&domain.as_str()) {
        return None;
    }
    let label = domain.split('.').next().unwrap_or_default();
    let prefix = format!(".{}", &host[..host.len() - domain.len()]);
    PROTECTED.iter().copied().find(|target| {
        if prefix.contains(&format!(".{target}.")) {
            return true; // "chatgpt.com.login-help.xyz"
        }
        let real = target.split('.').next().unwrap_or_default();
        // Short names (x, live) give too many false alarms with one-letter differences.
        real.len() >= 5
            && label.len().abs_diff(real.len()) <= 1
            && label != real
            && edit_distance(label.as_bytes(), real.as_bytes()) == 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_typos_and_swaps() {
        assert_eq!(find_lookalike("cgatgpt.com"), Some("chatgpt.com"));
        assert_eq!(find_lookalike("chtagpt.com"), Some("chatgpt.com"));
        assert_eq!(find_lookalike("www.paypa1.com"), Some("paypal.com"));
        assert_eq!(find_lookalike("steamcommunlty.com"), Some("steamcommunity.com"));
        assert_eq!(find_lookalike("discrod.com"), Some("discord.com"));
    }

    #[test]
    fn catches_real_name_in_front_of_fake_domain() {
        assert_eq!(find_lookalike("chatgpt.com.login-help.xyz"), Some("chatgpt.com"));
        assert_eq!(find_lookalike("paypal.com.secure.verify.ru"), Some("paypal.com"));
    }

    #[test]
    fn leaves_real_sites_alone() {
        for host in [
            "chatgpt.com", "mail.google.com", "www.youtube.com", "google.de", "amazon.co.uk",
            "discordapp.com", "github.io", "localhost", "192.168.1.1", "gitlab.com",
            "duckduckgo.com", "example.com", "x.co", "stackoverflow.com",
        ] {
            assert_eq!(find_lookalike(host), None, "{host}");
        }
    }

    #[test]
    fn strips_tracking_parameters() {
        assert_eq!(strip_tracking("https://a.com/p?utm_source=x&id=5&fbclid=abc#top").as_deref(), Some("https://a.com/p?id=5#top"));
        assert_eq!(strip_tracking("https://a.com/?gclid=1").as_deref(), Some("https://a.com/"));
        assert_eq!(strip_tracking("https://a.com/?q=utm_source"), None);
        assert_eq!(strip_tracking("https://a.com/#x?utm_source=1"), None);
        assert_eq!(strip_tracking("https://a.com/"), None);
    }

    #[test]
    fn per_site_shields() {
        assert_eq!(host_of("https://user@Www.Example.com:8080/x?y").as_deref(), Some("www.example.com"));
        assert_eq!(host_of("file:///C:/x"), None);
        set_config(Config { off: vec!["example.org".into()], ..config() });
        assert!(!enabled_for("https://news.example.org/a"));
        assert!(enabled_for("https://example.com/"));
        set_config(Config { off: vec![], ..config() });
    }

    #[test]
    fn registrable_domains() {
        assert_eq!(registrable_domain("a.b.amazon.co.uk"), "amazon.co.uk");
        assert_eq!(registrable_domain("mail.google.com."), "google.com");
    }

    #[test]
    fn blocks_trackers_but_not_pages() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/lists");
        load_lists(&dir);
        assert!(should_block(
            "https://www.google-analytics.com/analytics.js",
            "https://example.com/",
            "script"
        ));
        assert!(should_block(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://example.com/",
            "script"
        ));
        assert!(!should_block("https://example.com/app.js", "https://example.com/", "script"));
        assert!(!should_block("https://duckduckgo.com/", "", "document"));

        // Cosmetic: DuckDuckGo's "Upgrade to our browser" popover and generic ad classes.
        let (ddg, _) = page_scripts("https://duckduckgo.com/?q=hello", true).unwrap();
        assert!(ddg.contains("serp-popover-promo"));
        assert!(generic_css("https://example.com/", &["adsbygoogle-wrapper".into(), "article".into()], &[]) == ".adsbygoogle-wrapper{display:none!important}\n");
        assert!(page_scripts("file:///C:/x.html", true).is_none());
    }
}
