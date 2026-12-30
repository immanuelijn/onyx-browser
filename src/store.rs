//! Onyx's own files next to the Chromium profile: history, last session, window size, site icons and Shields stats.
//! Everything here runs on the UI thread.

use crate::app;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{cell::RefCell, collections::HashMap, path::PathBuf, sync::atomic::Ordering};

const MAX_HISTORY: usize = 3000;

#[derive(Serialize, Deserialize, Clone)]
pub struct Visit {
    pub url: String,
    pub title: String,
    /// Milliseconds since 1970, like JavaScript's Date.now().
    pub time: u64,
}

#[derive(Serialize, Deserialize, Default, Clone, Copy)]
pub struct WindowSize {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

fn path(name: &str) -> PathBuf {
    let profile = app::profile_dir();
    profile.parent().map(|p| p.join(name)).unwrap_or(profile)
}

pub fn load<T: DeserializeOwned>(name: &str) -> Option<T> {
    load_from(&path(name))
}

pub fn load_from<T: DeserializeOwned>(file: &std::path::Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(file).ok()?).ok()
}

enum Write {
    File(PathBuf, PathBuf, Vec<u8>),
    Flush(std::sync::mpsc::SyncSender<()>),
}

/// One writer thread, so disk writes never stall the UI thread (it routes input and scrolling),
/// and writes of the same file still land in order.
fn writer() -> &'static std::sync::Mutex<std::sync::mpsc::Sender<Write>> {
    static WRITER: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<Write>>> = std::sync::OnceLock::new();
    WRITER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for job in rx {
                match job {
                    // A temporary file first, so a crash mid-write can't leave a broken file.
                    Write::File(target, temp, json) => {
                        if let Err(e) = std::fs::write(&temp, json).and_then(|_| std::fs::rename(&temp, &target)) {
                            eprintln!("Onyx: could not save {}: {e}", target.display());
                        }
                    }
                    Write::Flush(done) => drop(done.send(())),
                }
            }
        });
        std::sync::Mutex::new(tx)
    })
}

pub fn save<T: Serialize>(name: &str, value: &T) {
    save_to(&path(name), value);
}

pub fn save_to<T: Serialize>(file: &std::path::Path, value: &T) {
    let Ok(json) = serde_json::to_vec(value) else { return };
    let mut temp = file.as_os_str().to_owned();
    temp.push(".tmp");
    let job = Write::File(file.to_path_buf(), temp.into(), json);
    let _ = writer().lock().map(|w| w.send(job));
}

/// Waits until every save so far is on disk (before quitting).
pub fn flush() {
    let (done, wait) = std::sync::mpsc::sync_channel(0);
    if writer().lock().is_ok_and(|w| w.send(Write::Flush(done)).is_ok()) {
        let _ = wait.recv();
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

// ---------- History ----------

thread_local! {
    static HISTORY: RefCell<Option<Vec<Visit>>> = const { RefCell::new(None) };
    static SAVE_PENDING: RefCell<bool> = const { RefCell::new(false) };
}

fn with_history<R>(f: impl FnOnce(&mut Vec<Visit>) -> R) -> R {
    HISTORY.with(|h| f(h.borrow_mut().get_or_insert_with(|| load("history.json").unwrap_or_default())))
}

/// Saves history a moment later, so a burst of changes (address, then title) is one write.
fn save_history_soon() {
    if SAVE_PENDING.with(|p| p.replace(true)) {
        return;
    }
    crate::client::ui_task_later(1500, || {
        SAVE_PENDING.with(|p| *p.borrow_mut() = false);
        with_history(|h| save("history.json", h));
    });
}

/// Before quitting: history and icons changed in the last moments (a just-cleared history too).
pub fn save_pending() {
    if SAVE_PENDING.with(|p| p.replace(false)) {
        with_history(|h| save("history.json", h));
    }
    if ICONS_PENDING.with(|p| p.replace(false)) {
        with_icons(|i| save("icons.json", i));
    }
}

pub fn add_visit(url: &str) {
    if !url.starts_with("http") {
        return;
    }
    with_history(|h| {
        if h.last().is_some_and(|v| v.url == url) {
            return; // reload, or the same page reported twice
        }
        // A page rewriting its own address in a loop (pushState) is one visit, not thousands pushing the rest out.
        if let Some(last) = h.last_mut().filter(|v| now() - v.time < 1000 && site_of(&v.url) == site_of(url)) {
            last.url = url.into();
            return;
        }
        h.push(Visit { url: url.into(), title: String::new(), time: now() });
        if h.len() > MAX_HISTORY {
            h.drain(..h.len() - MAX_HISTORY);
        }
    });
    save_history_soon();
}

/// Pages get their title after their address: fill it into the latest visit of that page.
pub fn set_title(url: &str, title: &str) {
    let changed = with_history(|h| match h.iter_mut().rev().take(20).find(|v| v.url == url) {
        Some(v) if v.title != title => {
            v.title = title.into();
            true
        }
        _ => false,
    });
    if changed {
        save_history_soon();
    }
}

/// The title a page had when it was last visited.
pub fn title_of(url: &str) -> Option<String> {
    with_history(|h| h.iter().rev().find(|v| v.url == url && !v.title.is_empty()).map(|v| v.title.clone()))
}

pub fn history() -> Vec<Visit> {
    with_history(|h| h.clone())
}

pub fn delete_visits(url: &str) {
    with_history(|h| h.retain(|v| v.url != url));
    save_history_soon();
}

/// Visits from another browser, merged in time order; the newest MAX_HISTORY are kept.
pub fn import_history(visits: Vec<Visit>) {
    with_history(|h| {
        h.extend(visits);
        h.sort_by_key(|v| v.time);
        h.dedup_by(|a, b| a.time == b.time && a.url == b.url);
        if h.len() > MAX_HISTORY {
            h.drain(..h.len() - MAX_HISTORY);
        }
        save("history.json", h);
    });
}

pub fn clear_history() {
    with_history(|h| h.clear());
    save_history_soon();
}

/// "youtube.com" for https://www.youtube.com/watch: the key for top sites and icons, as Onyx's pages' siteName().
pub fn site_of(url: &str) -> Option<String> {
    crate::shields::host_of(url).map(|h| h.trim_start_matches("www.").to_string())
}

/// Most visited sites: (site, latest page title, visits), busiest first.
pub fn top_sites(limit: usize) -> Vec<(String, String, usize)> {
    let mut sites: HashMap<String, (String, usize)> = HashMap::new();
    with_history(|h| {
        for v in h.iter() {
            if let Some(site) = site_of(&v.url) {
                let entry = sites.entry(site).or_default();
                entry.1 += 1;
                if !v.title.is_empty() {
                    entry.0 = v.title.clone();
                }
            }
        }
    });
    let mut list: Vec<_> = sites.into_iter().map(|(site, (title, n))| (site, title, n)).collect();
    list.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    list.truncate(limit);
    list
}

// ---------- Site icons ----------
// Favicons saved as data: URLs, so the new tab page, sidebar and bookmarks bar show real icons
// without contacting any website. They are fetched by the tab that already shows the site.

const MAX_ICONS: usize = 600;

thread_local! {
    static ICONS: RefCell<Option<HashMap<String, String>>> = const { RefCell::new(None) };
    static ICONS_PENDING: RefCell<bool> = const { RefCell::new(false) };
}

fn with_icons<R>(f: impl FnOnce(&mut HashMap<String, String>) -> R) -> R {
    ICONS.with(|i| f(i.borrow_mut().get_or_insert_with(|| load("icons.json").unwrap_or_default())))
}

/// Has an icon, or is known to have none (an empty entry). save_icon only fetches a real one
/// for sites without any entry, or with an empty one.
pub fn has_icon(site: &str) -> bool {
    with_icons(|i| i.contains_key(site))
}

pub fn has_real_icon(site: &str) -> bool {
    with_icons(|i| i.get(site).is_some_and(|d| !d.is_empty()))
}

/// The site has no /favicon.ico: remembered as an empty icon (the pages show a letter).
pub fn set_no_icon(site: &str) {
    if !has_icon(site) {
        set_icon_data(site, String::new());
    }
}

pub fn set_icon(site: &str, png: &[u8]) {
    set_icon_data(site, format!("data:image/png;base64,{}", base64(png)));
}

fn set_icon_data(site: &str, data: String) {
    with_icons(|i| {
        if i.len() >= MAX_ICONS && !i.contains_key(site) {
            // shortcut: drops an arbitrary icon when full; keep a last-used time if users notice.
            if let Some(key) = i.keys().next().cloned() {
                i.remove(&key);
            }
        }
        i.insert(site.to_string(), data);
    });
    if !ICONS_PENDING.with(|p| p.replace(true)) {
        crate::client::ui_task_later(2000, || {
            ICONS_PENDING.with(|p| *p.borrow_mut() = false);
            with_icons(|i| save("icons.json", i));
        });
    }
}

/// Icons for the given sites (those Onyx has).
pub fn icons(sites: &[&str]) -> HashMap<String, String> {
    with_icons(|i| sites.iter().filter_map(|s| i.get(*s).map(|d| (s.to_string(), d.clone()))).collect())
}

pub fn clear_icons() {
    with_icons(|i| i.clear());
    save("icons.json", &HashMap::<String, String>::new());
}

pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { TABLE[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

// ---------- Shields stats ----------

pub fn load_stats() {
    let total: u64 = load("stats.json").unwrap_or(0);
    crate::shields::TOTAL_BLOCKED.store(total, Ordering::Relaxed);
}

pub fn save_stats() {
    save("stats.json", &crate::shields::TOTAL_BLOCKED.load(Ordering::Relaxed));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_sites_counts_visits_per_site() {
        HISTORY.with(|h| {
            *h.borrow_mut() = Some(vec![
                Visit { url: "https://www.a.com/1".into(), title: "A one".into(), time: 1 },
                Visit { url: "https://b.com/".into(), title: "B".into(), time: 2 },
                Visit { url: "https://a.com/2".into(), title: "A two".into(), time: 3 },
            ])
        });
        let top = top_sites(5);
        assert_eq!(top[0], ("a.com".to_string(), "A two".to_string(), 2));
        assert_eq!(top[1].0, "b.com");
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe]), "//4=");
    }
}
