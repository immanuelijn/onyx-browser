//! Onyx's menus: the main (⋯) menu, tab, Shields, bookmark and sidebar-site menus, and pages'
//! right-click menus. menu.html draws them with icons; each item runs a browser::command, so
//! menus, keys and buttons share one code path. Page menus answer CEF's callback instead.

use crate::{browser, client};
use cef::*;
use serde_json::{Value, json};
use std::cell::RefCell;

const WIDTH: i32 = 292;
const ITEM: i32 = 32;
const SEPARATOR: i32 = 9;
const ZOOM_ROW: i32 = 40;
const PADDING: i32 = 6;

thread_local! {
    /// Commands of the menu that is open now, by item index.
    static COMMANDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// A page's right-click menu waiting for the user's choice.
    static CONTEXT: RefCell<Option<RunContextMenuCallback>> = const { RefCell::new(None) };
}

enum Item {
    Command { label: String, icon: &'static str, key: &'static str, command: String, checked: Option<bool>, enabled: bool },
    Separator,
    Zoom,
}

fn item(icon: &'static str, label: &str, command: impl Into<String>) -> Item {
    Item::Command { label: label.into(), icon, key: "", command: command.into(), checked: None, enabled: true }
}

fn keyed(icon: &'static str, label: &str, command: &str, key: &'static str) -> Item {
    Item::Command { label: label.into(), icon, key, command: command.into(), checked: None, enabled: true }
}

fn check(icon: &'static str, label: &str, command: &str, on: bool) -> Item {
    Item::Command { label: label.into(), icon, key: "", command: command.into(), checked: Some(on), enabled: true }
}

fn main_menu() -> Vec<Item> {
    let (sidebar, bar, simple) = browser::with(|s| (s.sidebar_shown(), browser::bookmarks_bar_shown(), s.simple_mode()));
    let mut items = vec![
        keyed("plus", "New tab", "new", "Ctrl+T"),
        keyed("mask", "New private tab", "private", "Ctrl+Shift+N"),
        item("lock", "New container tab", "container"),
        item("globe", "New container tab through a proxy…", "container-proxy"),
        keyed("layout", "New instance", "new-instance", "Ctrl+Alt+Q"),
        keyed("reopen", "Reopen closed tab", "reopen", "Ctrl+Shift+T"),
        Item::Separator,
        Item::Zoom,
        Item::Separator,
        keyed("history", "History", "open history", "Ctrl+H"),
        keyed("star", "Bookmarks", "open bookmarks", "Ctrl+Shift+O"),
        keyed("download", "Downloads", "open downloads", "Ctrl+J"),
        Item::Separator,
        keyed("search", "Commands…", "palette", "Ctrl+K"),
        keyed("search", "Search tabs…", "search-tabs", "Ctrl+Shift+A"),
        keyed("search", "Find in all tabs…", "find-all-ask", "Ctrl+Shift+F"),
        keyed("search", "Find on page…", "find-open", "Ctrl+F"),
        keyed("book", "Reader view", "reader", "F9"),
        item("globe", "Translate this page (Google Translate)", "translate"),
        item("panel", "Show this page in the side panel", "panel-page"),
        item("apps", "Extensions…", "extensions"),
        keyed("image", "Screenshot of this page", "screenshot", "Ctrl+Shift+S"),
        keyed("print", "Print…", "print", "Ctrl+P"),
        keyed("source", "View page source", "view-source", "Ctrl+U"),
        keyed("code", "Developer tools", "devtools", "F12"),
        Item::Separator,
        check("layout", "Simple mode", "pref-toggle simple", simple),
        check("sidebar", "Show sidebar", "pref-toggle sidebar", sidebar),
        check("bookmarks-bar", "Show bookmarks bar", "pref-toggle bookmarksBar", bar),
        Item::Separator,
        item("settings", "Settings", "open settings"),
    ];
    if simple {
        // Simple mode hides both; their switches come back with the full layout.
        items.retain(|i| !matches!(i, Item::Command { command, .. } if command.ends_with("sidebar") || command.ends_with("bookmarksBar")));
    }
    items
}

fn tab_menu(id: u32) -> Vec<Item> {
    let (pinned, muted, group, groups) = browser::with(|s| {
        let t = s.tabs.iter().find(|t| t.id == id);
        let mut groups: Vec<String> = s.tabs.iter().map(|t| t.group.clone()).filter(|g| !g.is_empty()).collect();
        groups.dedup();
        (t.is_some_and(|t| t.pinned), t.is_some_and(|t| t.muted), t.map(|t| t.group.clone()).unwrap_or_default(), groups)
    });
    let mut items = vec![
        item("plus", "New tab to the right", format!("new-right {id}")),
        Item::Separator,
        item("reload", "Reload", format!("reload-tab {id}")),
        item("duplicate", "Duplicate", format!("duplicate {id}")),
        item("pin", if pinned { "Unpin" } else { "Pin" }, format!("pin {id}")),
        item(if muted { "sound" } else { "muted" }, if muted { "Unmute site" } else { "Mute site" }, format!("mute {id}")),
        Item::Separator,
        item("close", "Close", format!("close {id}")),
        item("close-others", "Close other tabs", format!("close-others {id}")),
        item("close-right", "Close tabs to the right", format!("close-right {id}")),
        Item::Separator,
        keyed("reopen", "Reopen closed tab", "reopen", "Ctrl+Shift+T"),
    ];
    // Tab groups, after "Mute site".
    let mut grouping = vec![Item::Separator];
    if group.is_empty() {
        grouping.push(item("folder", "Add to new group", format!("group-new {id}")));
        grouping.extend(groups.iter().take(6).map(|g| item("folder", &format!("Add to “{g}”"), format!("group-add {id} {g}"))));
    } else {
        grouping.push(item("folder", "Rename group…", format!("group-rename-ask {id}")));
        grouping.push(item("minus", "Remove from group", format!("group-remove {id}")));
        grouping.push(item("close", "Close the group's tabs", format!("group-close {id}")));
    }
    grouping.push(item("history", "Put to sleep", format!("sleep {id}")));
    items.splice(6..6, grouping);
    items
}

fn bookmark_menu(url: &str) -> Vec<Item> {
    vec![
        item("open", "Open", format!("go-url {url}")),
        item("plus", "Open in new tab", format!("tab {url}")),
        item("mask", "Open in private tab", format!("tab-private {url}")),
        item("layout", "Open in new instance", format!("new-instance {url}")),
        Item::Separator,
        item("trash", "Remove bookmark", format!("bookmark-remove {url}")),
    ]
}

fn site_menu(url: &str) -> Vec<Item> {
    vec![
        item("panel", "Open in side panel", format!("panel {url}")),
        item("plus", "Open in new tab", format!("tab {url}")),
        Item::Separator,
        item("trash", "Remove from sidebar", format!("sidebar-remove {url}")),
    ]
}

/// The items as menu.html wants them, the menu's height, and the commands by item index.
fn to_page(items: Vec<Item>) -> (Value, i32, Vec<String>) {
    let mut commands = Vec::new();
    let mut height = 2 * PADDING;
    let list: Vec<Value> = items
        .into_iter()
        .map(|entry| match entry {
            Item::Separator => {
                height += SEPARATOR;
                json!({ "type": "separator" })
            }
            Item::Zoom => {
                height += ZOOM_ROW;
                let zoom = browser::active_zoom();
                json!({ "type": "zoom", "value": zoom })
            }
            Item::Command { label, icon, key, command, checked, enabled } => {
                height += ITEM;
                commands.push(command);
                json!({ "type": "item", "index": commands.len() - 1, "label": label, "icon": icon, "key": key, "checked": checked, "enabled": enabled })
            }
        })
        .collect();
    (json!(list), height, commands)
}

/// Shows menu `kind` at `point` (window coordinates). `about` is the tab id, bookmark or site it is for.
pub fn show(kind: &str, point: Point, about: &str, active_tab: u32) {
    if kind == "shieldmenu" {
        // The Shields panel: menu.html draws it and asks for its data (browser.rs shields_panel_data).
        cancel_context();
        COMMANDS.with(|c| c.borrow_mut().clear());
        let bounds = Rect { x: point.x, y: point.y, width: 344, height: 260 };
        return browser::show_menu(kind, &json!({ "panel": "shields", "data": browser::shields_panel_data() }), bounds, true);
    }
    let tab = about.parse::<u32>().unwrap_or(active_tab);
    let (items, align_right) = match kind {
        "tabmenu" => (tab_menu(tab), false),
        "bookmarkmenu" => (bookmark_menu(about), false),
        "sitemenu" => (site_menu(about), false),
        _ => (main_menu(), true),
    };
    let (list, height, commands) = to_page(items);
    COMMANDS.with(|c| *c.borrow_mut() = commands);
    cancel_context();
    let bounds = Rect { x: point.x, y: point.y, width: WIDTH, height };
    let key = if about.is_empty() { kind.to_string() } else { format!("{kind} {about}") };
    browser::show_menu(&key, &list, bounds, align_right);
}

/// Saved logins under a login field (`point` in window coordinates): picking one fills the form.
pub fn show_logins(point: Point, logins: &[(u64, String)], suggest: bool) {
    let mut items: Vec<Item> = suggest.then(|| item("lock", "Use a strong password", "login-generate")).into_iter().collect();
    items.extend(logins
        .iter()
        .map(|(id, user)| item("lock", if user.is_empty() { "(no username)" } else { user }, format!("login-fill {id}"))));
    items.push(Item::Separator);
    items.push(item("settings", "Manage passwords", "open passwords"));
    let (list, height, commands) = to_page(items);
    COMMANDS.with(|c| *c.borrow_mut() = commands);
    cancel_context();
    browser::show_menu("logins", &list, Rect { x: point.x, y: point.y, width: WIDTH, height }, false);
}

/// A page's right-click menu, as CEF built it (with Onyx's items from client.rs).
pub enum ContextItem {
    Command { id: i32, label: String, enabled: bool },
    Separator,
    Skip,
}

/// Icons for CEF's own menu items and Onyx's (client.rs MENU_*).
fn context_icon(id: i32) -> &'static str {
    match id {
        100 => "back",
        101 => "forward",
        102 | 103 => "reload",
        104 => "close",
        110 => "undo",
        111 => "redo",
        112 => "cut",
        113 => "copy",
        114 | 115 => "paste",
        116 => "trash",
        117 => "select-all",
        130 => "search",
        131 => "print",
        132 => "source",
        206 => "book",
        26500 => "code",
        26501 => "plus",
        26502 => "mask",
        26503 => "search",
        26504 => "image",
        26505 => "link",
        _ => "",
    }
}

/// "&Back" -> "Back", "Fish && Chips" -> "Fish & Chips".
fn clean_label(label: &str) -> String {
    label.replace("&&", "\u{0}").replace('&', "").replace('\u{0}', "&")
}

/// Shows a page's right-click menu. False if Onyx can't place it (then CEF shows its own).
pub fn show_context(browser: &Browser, point: Point, items: Vec<ContextItem>, callback: RunContextMenuCallback) -> bool {
    let Some(point) = browser::point_in_window(browser, point.x, point.y) else { return false };
    let mut entries: Vec<Item> = Vec::new();
    for entry in items {
        match entry {
            // No separators at the start, end or twice in a row.
            ContextItem::Separator if entries.last().is_some_and(|e| !matches!(e, Item::Separator)) => entries.push(Item::Separator),
            ContextItem::Command { id, label, enabled } => entries.push(Item::Command {
                label: clean_label(&label),
                icon: context_icon(id),
                key: "",
                command: format!("ctx {id}"),
                checked: None,
                enabled,
            }),
            _ => {}
        }
    }
    if matches!(entries.last(), Some(Item::Separator)) {
        entries.pop();
    }
    if entries.is_empty() {
        callback.cancel();
        return true;
    }
    let (list, height, commands) = to_page(entries);
    browser::hide_menu();
    COMMANDS.with(|c| *c.borrow_mut() = commands);
    CONTEXT.with(|c| *c.borrow_mut() = Some(callback));
    let bounds = Rect { x: point.x, y: point.y, width: WIDTH, height };
    browser::show_menu("context", &list, bounds, false);
    true
}

/// The user picked item `index` of the open menu.
pub fn run(index: usize) {
    let Some(command) = COMMANDS.with(|c| c.borrow().get(index).cloned()) else { return };
    if let Some(id) = command.strip_prefix("ctx ").and_then(|id| id.parse::<i32>().ok()) {
        if let Some(callback) = CONTEXT.with(|c| c.borrow_mut().take()) {
            callback.cont(id, EventFlags::default());
        }
        return;
    }
    if !command.is_empty() {
        client::ui_task(move || browser::command(&command, None));
    }
}

/// The menu closed without a choice: a waiting page menu must hear that too.
pub fn cancel_context() {
    if let Some(callback) = CONTEXT.with(|c| c.borrow_mut().take()) {
        callback.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_labels_and_sizes() {
        assert_eq!(clean_label("&Back"), "Back");
        assert_eq!(clean_label("Fish && Chips"), "Fish & Chips");
        let (list, height, commands) = to_page(vec![item("plus", "A", "a"), Item::Separator, item("plus", "B", "b")]);
        assert_eq!(height, 2 * PADDING + 2 * ITEM + SEPARATOR);
        assert_eq!(commands, ["a", "b"]);
        assert_eq!(list[2]["index"], 1);
    }
}
