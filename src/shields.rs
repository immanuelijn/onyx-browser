//! Onyx Shields: ad/tracker blocking (Brave's adblock-rust), link cleaning, per-site settings
//! and fake-site (lookalike) detection.

use adblock::{
    Engine,
    lists::{FilterSet, ParseOptions},
    request::Request,
    resources::{MimeType, PermissionMask, Resource, ResourceType},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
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
    /// Fingerprinting protection: pages get slightly made-up canvas, WebGL, audio and CPU values.
    pub fingerprint: bool,
    /// Sites (registrable domains) where the user turned fingerprinting protection off.
    pub fp_off: Vec<String>,
    /// Random each time Onyx starts: each site's made-up values are derived from it.
    pub seed: u32,
}

static CONFIG: RwLock<Config> =
    RwLock::new(Config { off: Vec::new(), gpc: true, strip: true, youtube: true, fingerprint: true, fp_off: Vec::new(), seed: 0 });

impl Config {
    /// Does this page (by host) get fingerprinting protection?
    pub fn farbles(&self, host: &str) -> bool {
        let site = registrable_domain(host);
        self.fingerprint && !self.off.contains(&site) && !self.fp_off.contains(&site)
    }

    /// The number a site's made-up values come from: the same all session, different per site.
    pub fn seed_for(&self, host: &str) -> u32 {
        // FNV-1a over the site, mixed with the session's random seed.
        registrable_domain(host).bytes().fold(0x811c9dc5u32 ^ self.seed, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
    }
}

/// A new random number each time Onyx starts (see Config::seed).
pub fn session_seed() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    static SEED: OnceLock<u32> = OnceLock::new();
    *SEED.get_or_init(|| {
        let random = std::collections::hash_map::RandomState::new().build_hasher().finish() as u32;
        // An instance keeps its seed: each one looks like its own, lasting device to sites.
        if crate::app::instance().is_none() {
            return random;
        }
        let file = crate::app::profile_dir().with_file_name("fingerprint-seed");
        std::fs::read_to_string(&file).ok().and_then(|s| s.trim().parse().ok()).unwrap_or_else(|| {
            let _ = std::fs::write(&file, random.to_string());
            random
        })
    })
}
/// Preferences for page.js: mouse gestures, and the picture-in-picture button over videos.
pub static GESTURES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static PIP_BUTTON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Sites the user blocks themselves (Settings → Shields, or "Block" in the activity feed).
static USER_BLOCK: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Reads "my rules": one site per line (example.com, or ||example.com^ as in filter lists).
/// Returns the sites kept. shortcut: sites only, no paths or options; full rules need the engine rebuilt.
pub fn parse_user_rules(text: &str) -> Vec<String> {
    let mut sites: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches("||").trim_start_matches("https://").trim_start_matches("http://");
        let host = line.split(['/', '^', '$', ' ']).next().unwrap_or_default().trim_start_matches("www.").to_ascii_lowercase();
        let valid = host.contains('.') && !host.starts_with('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if valid && !sites.contains(&host) {
            sites.push(host);
        }
    }
    sites
}

pub fn set_user_rules(sites: Vec<String>) {
    if let Ok(mut rules) = USER_BLOCK.write() {
        *rules = sites;
    }
}

pub fn user_rules() -> Vec<String> {
    USER_BLOCK.read().map(|r| r.clone()).unwrap_or_default()
}

/// Is this host, or a site it belongs to, on the user's own block list?
fn user_blocked(host: &str) -> bool {
    USER_BLOCK.read().is_ok_and(|rules| rules.iter().any(|r| host == r || host.strip_suffix(r.as_str()).is_some_and(|rest| rest.ends_with('.'))))
}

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
/// Per tab (CEF browser id): how many requests were blocked on the open page, and the first
/// addresses blocked (for the Shields panel's list).
static PAGE_BLOCKED: Mutex<Option<HashMap<i32, (u32, Vec<String>)>>> = Mutex::new(None);
const LISTED: usize = 200;

/// Counts a blocked request for a tab (by CEF browser id).
pub fn count_block(browser_id: i32, url: &str) {
    TOTAL_BLOCKED.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut map) = PAGE_BLOCKED.lock() {
        let (count, urls) = map.get_or_insert_with(HashMap::new).entry(browser_id).or_default();
        *count += 1;
        if urls.len() < LISTED {
            urls.push(url.chars().take(300).collect());
        }
    }
}

/// Blocked on the page currently open in this tab.
pub fn blocked_on_page(browser_id: i32) -> u32 {
    PAGE_BLOCKED.lock().ok().and_then(|m| m.as_ref()?.get(&browser_id).map(|e| e.0)).unwrap_or(0)
}

/// The addresses blocked on the page open in this tab (up to 200).
pub fn blocked_list(browser_id: i32) -> Vec<String> {
    PAGE_BLOCKED.lock().ok().and_then(|m| m.as_ref()?.get(&browser_id).map(|e| e.1.clone())).unwrap_or_default()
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
    filters.add_filter_list(ONYX_RULES.to_string(), ParseOptions::default());
    let mut engine = Engine::new_with_filter_set(filters);
    // Scriptlets (the small scripts behind ##+js(...) rules) and redirect stand-ins: Onyx's own,
    // plus the cookie-notice and YouTube ones in resources.json.
    let mut resources = onyx_resources();
    match std::fs::read_to_string(dir.join("resources.json")).map(|json| serde_json::from_str::<Vec<Resource>>(&json)) {
        Ok(Ok(list)) => resources.extend(list),
        Ok(Err(e)) => eprintln!("Onyx shields: bad resources.json: {e}"),
        Err(e) => eprintln!("Onyx shields: cannot read resources.json: {e}"),
    }
    engine.use_resources(resources);
    let _ = ENGINE.set(engine);
}

const ONYX_RULES: &str = include_str!("onyx-rules.txt");
const SCRIPTLETS_JS: &str = include_str!("scriptlets.js");
const REDIRECTS_JS: &str = include_str!("redirects.js");
/// Only uBlock Origin's own lists may use these (they can run any code on a page).
const TRUSTED: PermissionMask = PermissionMask::from_bits(1);

fn resource(name: &str, aliases: &[&str], mime: MimeType, bytes: &[u8]) -> Resource {
    Resource {
        name: name.to_string(),
        aliases: aliases.iter().map(|a| a.to_string()).collect(),
        kind: ResourceType::Mime(mime),
        content: BASE64_STANDARD.encode(bytes),
        dependencies: vec![],
        permission: PermissionMask::default(),
    }
}

/// Onyx's own scriptlets (scriptlets.js) and redirect stand-ins (redirects.js, redirects/).
fn onyx_resources() -> Vec<Resource> {
    let mut out = Vec::new();
    let mut helpers = Vec::new();
    // Sections start at "// @<what> <name> [alias...] [trusted]" lines.
    for (file, js) in [("scriptlets", SCRIPTLETS_JS), ("redirects", REDIRECTS_JS)] {
        for section in js.split("\n// @").skip(1) {
            let (header, code) = section.split_once('\n').unwrap_or((section, ""));
            let mut words: Vec<&str> = header.split_whitespace().collect();
            let trusted = words.last() == Some(&"trusted");
            if trusted {
                words.pop();
            }
            let (Some(&what), Some(&name)) = (words.first(), words.get(1)) else { continue };
            let aliases = &words[2..];
            let code = code.trim();
            match (file, what) {
                ("scriptlets", "helper") => {
                    helpers.push(name.to_string());
                    out.push(resource(name, aliases, MimeType::FnJavascript, code.as_bytes()));
                }
                ("scriptlets", "scriptlet") => {
                    let mut r = resource(name, aliases, MimeType::ApplicationJavascript, code.as_bytes());
                    if trusted {
                        r.permission = TRUSTED;
                    }
                    out.push(r);
                }
                ("redirects", "redirect") => out.push(resource(name, aliases, MimeType::ApplicationJavascript, code.as_bytes())),
                _ => eprintln!("Onyx shields: unknown section {what} {name} in {file}.js"),
            }
        }
    }
    for r in out.iter_mut().filter(|r| r.kind == ResourceType::Mime(MimeType::ApplicationJavascript) && r.content.len() > 0) {
        if BASE64_STANDARD.decode(&r.content).is_ok_and(|c| c.starts_with(b"function ")) {
            r.dependencies = helpers.clone();
        }
    }
    let text: [(&str, &[&str], MimeType, &str); 6] = [
        ("noop.txt", &["nooptext"], MimeType::TextPlain, ""),
        ("noop.css", &["noopcss"], MimeType::TextCss, ""),
        ("noop.html", &["noopframe"], MimeType::TextHtml, "<!DOCTYPE html>"),
        ("noop.json", &["noopjson"], MimeType::ApplicationJson, "{}"),
        ("noop-vast2.xml", &["noopvast-2.0"], MimeType::TextXml, "<VAST version=\"2.0\"></VAST>"),
        ("noop-vast3.xml", &["noopvast-3.0", "noop-vast4.xml", "noopvast-4.0"], MimeType::TextXml, "<VAST version=\"3.0\"></VAST>"),
    ];
    for (name, aliases, mime, body) in text {
        out.push(resource(name, aliases, mime, body.as_bytes()));
    }
    let media: [(&str, &[&str], MimeType, &[u8]); 6] = [
        ("1x1.gif", &["1x1-transparent.gif", "abp-resource:1x1-transparent-gif"], MimeType::ImageGif, include_bytes!("redirects/1x1.gif")),
        ("2x2.png", &["2x2-transparent.png", "abp-resource:2x2-transparent-png"], MimeType::ImagePng, include_bytes!("redirects/2x2.png")),
        ("3x2.png", &["3x2-transparent.png", "abp-resource:3x2-transparent-png"], MimeType::ImagePng, include_bytes!("redirects/3x2.png")),
        ("32x32.png", &["32x32-transparent.png", "abp-resource:32x32-transparent-png"], MimeType::ImagePng, include_bytes!("redirects/32x32.png")),
        ("noop-0.1s.mp3", &["noopmp3-0.1s", "abp-resource:blank-mp3"], MimeType::AudioMp3, include_bytes!("redirects/noop-0.1s.mp3")),
        ("noop-1s.mp4", &["noopmp4-1s", "abp-resource:blank-mp4"], MimeType::VideoMp4, include_bytes!("redirects/noop-1s.mp4")),
    ];
    for (name, aliases, mime, bytes) in media {
        out.push(resource(name, aliases, mime, bytes));
    }
    out
}

/// What to do with a request.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    Block,
    /// Answer with this stand-in (MIME type, body) instead: pages that check for the blocked
    /// script find a harmless one.
    Redirect(String, Vec<u8>),
}

/// `kind` uses adblock's request type names (script, image, xhr, ...).
pub fn check(url: &str, source_url: &str, kind: &str) -> Verdict {
    // Network thread: the first requests after startup wait for the lists instead of slipping through.
    let engine = ENGINE.wait();
    if !url.starts_with("http") || !enabled_for(source_url) {
        return Verdict::Allow;
    }
    // The page itself always loads; what it fetches from a site on the user's list does not.
    if kind != "main_frame" && host_of(url).is_some_and(|h| user_blocked(&h)) {
        return Verdict::Block;
    }
    let Ok(request) = Request::new(url, source_url, kind, "GET") else { return Verdict::Allow };
    let result = engine.check_network_request(&request);
    if !result.should_block() {
        return Verdict::Allow;
    }
    match result.redirect.as_deref().and_then(decode_data_url) {
        Some((mime, body)) => Verdict::Redirect(mime, body),
        None => Verdict::Block,
    }
}

/// "data:text/plain;base64,AAAA" -> ("text/plain", bytes)
fn decode_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let (mime, data) = url.strip_prefix("data:")?.split_once(";base64,")?;
    Some((mime.to_string(), BASE64_STANDARD.decode(data).ok()?))
}

// ---------- Cosmetic filtering (hiding ads that come from the page itself) ----------

/// Console prefix the page script uses to send class and id names back for generic hiding.
pub const COSMETIC_PREFIX: &str = "onyx-cosmetic:";
/// Settings → "Reject cookie banners": pages get the banner clicker in PAGE_JS.
pub static REJECT_BANNERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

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
    let banners = REJECT_BANNERS.load(std::sync::atomic::Ordering::Relaxed);
    let setup = format!("(function () {{ {PAGE_JS} }})({css}, {generic}, {prefix}, {banners});", prefix = serde_json::to_string(COSMETIC_PREFIX).ok()?);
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
const [css, generic, prefix, banners] = arguments;
if (window.__onyxShields) return;
if (banners) {
  // Cookie banners: press the "reject" button of the common consent tools, once it shows.
  // shortcut: known buttons only (never guessed from text, so nothing else gets clicked); add selectors as tools appear.
  const REJECT = ['#onetrust-reject-all-handler', '.ot-pc-refuse-all-handler', '#CybotCookiebotDialogBodyButtonDecline',
    '#CybotCookiebotDialogBodyLevelButtonLevelOptinDeclineAll', '#didomi-notice-disagree-button', '.didomi-continue-without-agreeing',
    'button[data-testid="uc-deny-all-button"]', '.cmpboxbtnno', '.qc-cmp2-summary-buttons button[mode="secondary"]',
    'button.fc-cta-do-not-consent', '[data-cookiefirst-action="reject"]', '.cky-btn-reject', '.osano-cm-denyAll',
    '.cc-deny', '#W0wltc', 'button[data-cookiebanner="accept_only_essential_button"]'];
  const say = console.log.bind(console);
  let tries = 0;
  const timer = setInterval(() => {
    const button = REJECT.map((s) => document.querySelector(s)).find((b) => b && b.offsetParent);
    if (button) {
      button.click();
      say('onyx-activity:' + JSON.stringify({ w: 'Showed a cookie banner. Onyx pressed "reject" for you.', c: 'document.querySelector(' + JSON.stringify(REJECT.find((s) => button.matches(s))) + ').click()' }));
    }
    if (button || ++tries > 30) clearInterval(timer);
  }, 500);
}
window.__onyxShields = (text) => {
  if (!text) return;
  const style = document.createElement('style');
  style.textContent = text;
  (document.head || document.documentElement).appendChild(style);
};
window.__onyxShields(css);
if (!generic) return;
const log = console.log.bind(console); // sites often replace console.log with nothing
const seenClasses = new Set(), seenIds = new Set();
let newClasses = [], newIds = [], timer = 0;
const collect = (el) => {
  if (el.id && !seenIds.has(el.id)) { seenIds.add(el.id); newIds.push(el.id); }
  for (const c of el.classList || []) if (!seenClasses.has(c)) { seenClasses.add(c); newClasses.push(c); }
};
let pending = [];
const flush = () => {
  timer = 0;
  for (const root of pending) if (root.isConnected) scan(root);
  pending = [];
  while (newClasses.length || newIds.length) {
    log(prefix + JSON.stringify({ c: newClasses.splice(0, 3000), i: newIds.splice(0, 3000) }));
  }
};
const scan = (root) => {
  if (root.nodeType !== 1) return;
  collect(root);
  for (const el of root.querySelectorAll('[class],[id]')) collect(el);
};
const later = () => { if (!timer) timer = setTimeout(flush, 120); };
const start = () => {
  scan(document.documentElement);
  later();
  // Scan in batches, not on every change: pages that rebuild the DOM a lot stay smooth.
  new MutationObserver((records) => {
    for (const r of records) for (const n of r.addedNodes) if (n.nodeType === 1) pending.push(n);
    later();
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
    fn my_rules_block_sites_and_their_subdomains() {
        let sites = parse_user_rules("||Tracker.example^\nhttps://www.ads.test/path\nnot a site\n.bad\ntracker.example\n");
        assert_eq!(sites, vec!["tracker.example", "ads.test"]);
        set_user_rules(sites);
        assert!(user_blocked("tracker.example") && user_blocked("cdn.tracker.example"));
        assert!(!user_blocked("nottracker.example") && !user_blocked("example"));
        set_user_rules(Vec::new());
    }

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
        assert!(matches!(check("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=ca-pub-1", "https://news.example/", "script"),
            Verdict::Redirect(mime, body) if mime == "application/javascript" && String::from_utf8_lossy(&body).contains("loaded: true")));
        let blocked = |url: &str| check(url, "https://example.com/", "script") != Verdict::Allow;
        assert!(blocked("https://www.google-analytics.com/analytics.js"));
        assert!(blocked("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"));
        assert_eq!(check("https://example.com/app.js", "https://example.com/", "script"), Verdict::Allow);
        assert_eq!(check("https://duckduckgo.com/", "", "document"), Verdict::Allow);

        // Cosmetic: DuckDuckGo's "Upgrade to our browser" popover and generic ad classes.
        let (ddg, _) = page_scripts("https://duckduckgo.com/?q=hello", true).unwrap();
        assert!(ddg.contains("serp-popover-promo"));
        assert!(generic_css("https://example.com/", &["adsbygoogle-wrapper".into(), "article".into()], &[]) == ".adsbygoogle-wrapper{display:none!important}\n");
        assert!(page_scripts("file:///C:/x.html", true).is_none());
    }

    #[test]
    fn onyx_resources_parse_and_load() {
        let all = onyx_resources();
        let find = |name: &str| all.iter().find(|r| r.name == name || r.aliases.iter().any(|a| a == name)).unwrap();
        assert!(find("set.js").dependencies.contains(&"onyx-helpers.fn".to_string()));
        assert!(find("noopjs").dependencies.is_empty());
        let gpt = String::from_utf8(BASE64_STANDARD.decode(&find("googletagservices_gpt.js").content).unwrap()).unwrap();
        assert!(gpt.starts_with("(function") && gpt.contains("googletag"));
        assert_eq!(decode_data_url("data:text/plain;base64,aGk="), Some(("text/plain".into(), b"hi".to_vec())));

        // Scriptlet rules now produce code (they used to have nothing to call).
        let mut filters = FilterSet::new(false);
        filters.add_filter_list("example.com##+js(set, adBlockDetected, false)\nexample.com##+js(aopr, detector)\n||ads.example.com/gpt.js$script,redirect=googletagservices_gpt.js".into(), ParseOptions::default());
        let mut test = Engine::new_with_filter_set(filters);
        test.use_resources(onyx_resources());
        let script = test.url_cosmetic_resources("https://example.com/").injected_script;
        assert!(script.contains("function onyxSetConstant") && script.contains("onyxSetConstant(\"adBlockDetected\", \"false\")") && script.contains("function onyxMatcher"));
        assert!(script.contains("onyxAbortOnRead(\"detector\")"));
        let request = Request::new("https://ads.example.com/gpt.js", "https://example.com/", "script", "GET").unwrap();
        assert!(test.check_network_request(&request).redirect.unwrap().starts_with("data:application/javascript;base64,"));
        // Untrusted lists can't use trusted scriptlets.
        let mut untrusted = FilterSet::new(false);
        untrusted.add_filter_list("example.com##+js(trusted-click-element, button)".into(), ParseOptions::default());
        let mut plain = Engine::new_with_filter_set(untrusted);
        plain.use_resources(onyx_resources());
        assert!(!plain.url_cosmetic_resources("https://example.com/").injected_script.contains("onyxClickElement"));
    }
}
