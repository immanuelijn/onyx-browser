//! TP Shields: ad/tracker blocking (Brave's adblock-rust) and fake-site (lookalike) detection.

use adblock::{Engine, request::Request};
use std::{path::Path, sync::OnceLock};

static ENGINE: OnceLock<Engine> = OnceLock::new();

/// Loads the bundled filter lists. Runs once at startup on a background thread;
/// requests are let through until it finishes.
pub fn load_lists(dir: &Path) {
    let mut text = String::new();
    for name in ["easylist.txt", "easyprivacy.txt"] {
        match std::fs::read_to_string(dir.join(name)) {
            Ok(list) => text.push_str(&list),
            Err(e) => eprintln!("TP shields: cannot read {name}: {e}"),
        }
        text.push('\n');
    }
    let _ = ENGINE.set(Engine::new_with_list_text(text));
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
    }
}
