//! Onyx's own files next to the Chromium profile: history, last session, window size and Shields stats.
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
    serde_json::from_slice(&std::fs::read(path(name)).ok()?).ok()
}

/// Writes to a temporary file first, so a crash mid-write can't leave a broken file.
pub fn save<T: Serialize>(name: &str, value: &T) {
    let Ok(json) = serde_json::to_vec(value) else { return };
    let (target, temp) = (path(name), path(&format!("{name}.tmp")));
    if let Err(e) = std::fs::write(&temp, json).and_then(|_| std::fs::rename(&temp, &target)) {
        eprintln!("Onyx: could not save {name}: {e}");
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

pub fn add_visit(url: &str) {
    if !url.starts_with("http") {
        return;
    }
    with_history(|h| {
        if h.last().is_some_and(|v| v.url == url) {
            return; // reload, or the same page reported twice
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

pub fn history() -> Vec<Visit> {
    with_history(|h| h.clone())
}

pub fn delete_visits(url: &str) {
    with_history(|h| h.retain(|v| v.url != url));
    save_history_soon();
}

pub fn clear_history() {
    with_history(|h| h.clear());
    save_history_soon();
}

fn site_of(url: &str) -> Option<String> {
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
}
