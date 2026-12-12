//! TP Shields: ad/tracker blocking (Brave's adblock-rust) and fake-site (lookalike) detection.

use adblock::{
    Engine,
    lists::{FilterSet, ParseOptions},
    request::Request,
    resources::{PermissionMask, Resource},
};
use std::{path::Path, sync::OnceLock};

static ENGINE: OnceLock<Engine> = OnceLock::new();

/// Loads the bundled filter lists. Runs once at startup on a background thread;
/// requests are let through until it finishes.
pub fn load_lists(dir: &Path) {
    let mut filters = FilterSet::new(false);
    // uBlock Origin's own lists may use its "trusted" scriptlets; EasyList's may not.
    for (name, trusted) in [("easylist.txt", false), ("easyprivacy.txt", false), ("ubo.txt", true)] {
        match std::fs::read_to_string(dir.join(name)) {
            Ok(list) => {
                let permissions = if trusted { PermissionMask::from_bits(u8::MAX) } else { PermissionMask::default() };
                filters.add_filter_list(list, ParseOptions { permissions, ..Default::default() });
            }
            Err(e) => eprintln!("TP shields: cannot read {name}: {e}"),
        }
    }
    let mut engine = Engine::new_with_filter_set(filters);
    // Scriptlets: the small scripts behind ##+js(...) rules, e.g. against YouTube ads.
    match std::fs::read_to_string(dir.join("resources.json")).map(|json| serde_json::from_str::<Vec<Resource>>(&json)) {
        Ok(Ok(resources)) => engine.use_resources(resources),
        Ok(Err(e)) => eprintln!("TP shields: bad resources.json: {e}"),
        Err(e) => eprintln!("TP shields: cannot read resources.json: {e}"),
    }
    let _ = ENGINE.set(engine);
}

/// `kind` uses adblock's request type names (script, image, xhr, ...).
pub fn should_block(url: &str, source_url: &str, kind: &str) -> bool {
    let Some(engine) = ENGINE.get() else { return false };
    if !url.starts_with("http") {
        return false;
    }
    match Request::new(url, source_url, kind, "GET") {
        Ok(request) => engine.check_network_request(&request).should_block(),
        Err(_) => false,
    }
}

// ---------- Cosmetic filtering (hiding ads that come from the page itself) ----------

/// Console prefix the page script uses to send class and id names back for generic hiding.
pub const COSMETIC_PREFIX: &str = "tp-cosmetic:";

/// One CSS rule per selector: a single invalid selector would void a combined rule.
fn hide_css<'a>(selectors: impl IntoIterator<Item = &'a String>) -> String {
    selectors.into_iter().map(|s| format!("{s}{{display:none!important}}\n")).collect()
}

/// Scripts to run when a page starts loading: (hiding styles + generic-hiding helper, scriptlets).
/// Returns None for non-web pages or before the lists have loaded.
pub fn page_scripts(url: &str, top_frame: bool) -> Option<(String, String)> {
    let engine = ENGINE.get()?;
    if !url.starts_with("http") {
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
if (window.__tpShields) return;
window.__tpShields = (text) => {
  if (!text) return;
  const style = document.createElement('style');
  style.textContent = text;
  (document.head || document.documentElement).appendChild(style);
};
window.__tpShields(css);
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
