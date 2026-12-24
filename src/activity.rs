//! The activity feed: what the page in each tab tried to do, in plain words and as the call or
//! request behind it. Kept in memory only, never written to disk.

use std::collections::VecDeque;
use std::sync::Mutex;

use serde_json::{Value, json};

/// Printed to the console by fingerprint.js as `PREFIX{"w": words, "c": code}`; client.rs takes it out.
pub const PREFIX: &str = "onyx-activity:";
const KEEP: usize = 1500;

struct Event {
    browser: i32,
    at: u64,
    what: String,
    code: String,
    times: u32,
}

static FEED: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());

/// Records something the page in `browser` did. A repeat of that browser's last event only counts up.
pub fn note(browser: i32, what: impl Into<String>, code: impl Into<String>) {
    let (what, code) = (what.into(), code.into());
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let mut feed = FEED.lock().unwrap();
    if let Some(last) = feed.iter_mut().rev().find(|e| e.browser == browser).filter(|e| e.what == what && e.code == code) {
        last.times += 1;
        last.at = at;
        return;
    }
    if feed.len() >= KEEP {
        feed.pop_front();
    }
    feed.push_back(Event { browser, at, what, code, times: 1 });
}

/// A report from a page script (see PREFIX). Pages can print this too, so it is cut to size and only ever shown as text.
pub fn note_report(browser: i32, report: &str) {
    let Ok(v) = serde_json::from_str::<Value>(report) else { return };
    let cut = |s: &Value, max: usize| s.as_str().unwrap_or_default().chars().take(max).collect::<String>();
    let what = cut(&v["w"], 200);
    if !what.is_empty() {
        note(browser, what, cut(&v["c"], 300));
    }
}

/// The events of one browser, newest first.
pub fn feed(browser: i32) -> Value {
    let feed = FEED.lock().unwrap();
    feed.iter().rev().filter(|e| e.browser == browser).map(|e| json!({ "at": e.at, "what": e.what, "code": e.code, "times": e.times })).collect()
}

pub fn forget(browser: i32) {
    FEED.lock().unwrap().retain(|e| e.browser != browser);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_count_up_and_tabs_stay_apart() {
        note(-7, "a", "x");
        note(-8, "other tab", "");
        note(-7, "a", "x");
        note_report(-7, r#"{"w":"b","c":"y"}"#);
        note_report(-7, "not json");
        let mine = feed(-7);
        assert_eq!(mine.as_array().unwrap().len(), 2);
        assert_eq!(mine[0]["what"], "b");
        assert_eq!(mine[1]["times"], 2);
        forget(-7);
        assert_eq!(feed(-7).as_array().unwrap().len(), 0);
        forget(-8);
    }
}
