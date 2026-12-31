//! Writes the iPhone app's content rules (Safari's JSON format) from the block lists.
//! Run from mobile/core: cargo run --release --bin ios-rules

use adblock::lists::{FilterSet, ParseOptions};
use std::fs;

/// WebKit refuses a whole list with more rules than this.
const MOST: usize = 150_000;

fn main() {
    for (from, to) in [
        ("../../ui/lists/easylist.txt", "ads"),
        ("../../ui/lists/easyprivacy.txt", "trackers"),
        ("../lists/easylist-cookies.txt", "cookies"),
    ] {
        let mut filters = FilterSet::new(true);
        filters.add_filter_list(fs::read_to_string(from).expect(from), ParseOptions::default());
        let (rules, used) = filters.into_content_blocking().expect("debug filter set");
        assert!(rules.len() <= MOST, "{to}: {} rules, WebKit takes {MOST}", rules.len());
        let path = format!("../ios/Onyx/Rules/{to}.json");
        fs::create_dir_all("../ios/Onyx/Rules").unwrap();
        fs::write(&path, serde_json::to_string(&rules).unwrap()).unwrap();
        println!("{to}: {} rules from {} filters", rules.len(), used.len());
    }
}
