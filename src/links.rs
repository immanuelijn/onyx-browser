//! Web addresses: typed text to address or search, link cleaning and fake-site detection.
//! Shared with the Android app (mobile/core), so nothing here may use the rest of Onyx.

/// Host of an http(s) URL, lowercased.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

// ---------- Address bar ----------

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

/// Turns typed text into a web address, or a search when it is not one.
pub fn typed_url(input: &str, engine: &str) -> String {
    let text = input.trim();
    let has_scheme = ["http://", "https://", "file://", "about:", "view-source:"]
        .iter()
        .any(|s| text.to_ascii_lowercase().starts_with(s));
    if has_scheme {
        return text.to_string();
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or_default();
    let (host_name, port) = host.split_once(':').unwrap_or((host, "0"));
    let local = host_name == "localhost" || host_name.parse::<std::net::Ipv4Addr>().is_ok();
    if !text.contains(char::is_whitespace) && port.parse::<u16>().is_ok() && (local || is_domain(host_name)) {
        return format!("{}://{text}", if local { "http" } else { "https" });
    }
    search_url(engine, text)
}

/// "example.com", "sub.example.co.uk": labels of letters, digits and hyphens, ending in a
/// top-level domain of letters. So "3.5", "e.g.", "a@b.com" and "what...why" are searches.
fn is_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-'))
        && labels.last().is_some_and(|tld| tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic))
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
    let q = url.find('?')?;
    if url[..q].contains('#') {
        return None; // the "?" is inside the fragment
    }
    let end = url[q..].find('#').map_or(url.len(), |i| q + i);
    let tracks = |param: &str| {
        let name = param.split('=').next().unwrap_or_default();
        name.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("utm_")) || TRACKING_PARAMS.iter().any(|t| t.eq_ignore_ascii_case(name))
    };
    let params = || url[q + 1..end].split('&');
    if !params().any(tracks) {
        return None;
    }
    let mut clean = url[..q].to_string();
    for (i, param) in params().filter(|p| !tracks(p)).enumerate() {
        clean.push(if i == 0 { '?' } else { '&' });
        clean.push_str(param);
    }
    clean.push_str(&url[end..]);
    Some(clean)
}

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
