//! Native menus: the ⋯ menu, a tab's right-click menu and the Shields menu.
//! Each item runs a browser::command, so menus, keys and buttons share one code path.

use crate::{browser, client, shields};
use cef::*;
use std::cell::RefCell;

const FIRST_ID: i32 = 27000;

thread_local! {
    /// Commands of the menu that is open now, by item id - FIRST_ID.
    static COMMANDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

enum Item {
    Command { label: String, command: String, key: Option<(i32, bool, bool)>, checked: Option<bool>, enabled: bool },
    Separator,
}

fn item(label: &str, command: impl Into<String>) -> Item {
    Item::Command { label: label.into(), command: command.into(), key: None, checked: None, enabled: true }
}

/// An item with a keyboard shortcut shown next to it: (key code, shift, ctrl).
fn keyed(label: &str, command: &str, key: i32, shift: bool, ctrl: bool) -> Item {
    Item::Command { label: label.into(), command: command.into(), key: Some((key, shift, ctrl)), checked: None, enabled: true }
}

wrap_menu_model_delegate! {
    struct MenuDelegate;

    impl MenuModelDelegate {
        fn execute_command(&self, _menu_model: Option<&mut MenuModel>, command_id: ::std::os::raw::c_int, _event_flags: EventFlags) {
            let command = COMMANDS.with(|c| c.borrow().get((command_id - FIRST_ID) as usize).cloned());
            if let Some(command) = command {
                client::ui_task(move || browser::command(&command, None));
            }
        }
    }
}

fn main_menu() -> Vec<Item> {
    vec![
        keyed("New tab", "new", 0x54, false, true),
        keyed("New private tab", "private", 0x4E, true, true),
        keyed("Reopen closed tab", "reopen", 0x54, true, true),
        Item::Separator,
        keyed("History", "open history", 0x48, false, true),
        keyed("Bookmarks", "open bookmarks", 0x4F, true, true),
        keyed("Downloads", "open downloads", 0x4A, false, true),
        Item::Separator,
        keyed("Zoom in", "zoom-in", 0xBB, false, true),
        keyed("Zoom out", "zoom-out", 0xBD, false, true),
        keyed("Actual size", "zoom-reset", 0x30, false, true),
        keyed("Full screen", "fullscreen", 0x7A, false, false),
        Item::Separator,
        keyed("Find on page…", "find-open", 0x46, false, true),
        keyed("Print…", "print", 0x50, false, true),
        keyed("View page source", "view-source", 0x55, false, true),
        keyed("Developer tools", "devtools", 0x7B, false, false),
        Item::Separator,
        item("Settings", "open settings"),
    ]
}

fn tab_menu(id: u32) -> Vec<Item> {
    let (pinned, muted) = browser::with(|s| {
        let t = s.tabs.iter().find(|t| t.id == id);
        (t.is_some_and(|t| t.pinned), t.is_some_and(|t| t.muted))
    });
    vec![
        item("New tab to the right", format!("new-right {id}")),
        Item::Separator,
        item("Reload", format!("reload-tab {id}")),
        item("Duplicate", format!("duplicate {id}")),
        item(if pinned { "Unpin" } else { "Pin" }, format!("pin {id}")),
        item(if muted { "Unmute site" } else { "Mute site" }, format!("mute {id}")),
        Item::Separator,
        item("Close", format!("close {id}")),
        item("Close other tabs", format!("close-others {id}")),
        item("Close tabs to the right", format!("close-right {id}")),
        Item::Separator,
        keyed("Reopen closed tab", "reopen", 0x54, true, true),
    ]
}

fn shield_menu(id: u32) -> Vec<Item> {
    let browser = browser::with(|s| s.tabs.iter().find(|t| t.id == id).map(|t| t.view.clone())).and_then(|v| v.browser());
    let url = browser.as_ref().and_then(|b| b.main_frame()).map(|f| client::owned(f.url())).unwrap_or_default();
    let Some(host) = shields::host_of(&url) else {
        return vec![item("Shields settings…", "open settings")];
    };
    let site = shields::registrable_domain(&host);
    let blocked = browser.map(|b| shields::blocked_on_page(b.identifier())).unwrap_or(0);
    let on = shields::enabled_for(&url);
    vec![
        Item::Command { label: format!("Shields on for {site}"), command: "shields-toggle".into(), key: None, checked: Some(on), enabled: true },
        Item::Command {
            label: format!("{blocked} ads and trackers blocked on this page"),
            command: String::new(),
            key: None,
            checked: None,
            enabled: false,
        },
        Item::Separator,
        item("Shields settings…", "open settings"),
    ]
}

/// Shows menu `kind` below the toolbar point (x, y). `target` is the tab it is about.
pub fn show(kind: &str, x: i32, y: i32, target: u32) {
    let items = match kind {
        "tabmenu" => tab_menu(target),
        "shieldmenu" => shield_menu(target),
        _ => main_menu(),
    };
    let (Some(window), Some(toolbar)) = browser::with(|s| (s.window.clone(), s.toolbar.clone())) else { return };
    let Some(model) = menu_model_create(Some(&mut MenuDelegate::new())) else { return };
    let mut commands = Vec::new();
    for entry in items {
        match entry {
            Item::Separator => {
                model.add_separator();
            }
            Item::Command { label, command, key, checked, enabled } => {
                let id = FIRST_ID + commands.len() as i32;
                let label = CefString::from(label.as_str());
                if checked.is_some() { model.add_check_item(id, Some(&label)) } else { model.add_item(id, Some(&label)) };
                if let Some(on) = checked {
                    model.set_checked(id, on as i32);
                }
                if let Some((code, shift, ctrl)) = key {
                    model.set_accelerator(id, code, shift as i32, ctrl as i32, 0);
                }
                model.set_enabled(id, enabled as i32);
                commands.push(command);
            }
        }
    }
    COMMANDS.with(|c| *c.borrow_mut() = commands);
    let mut point = Point { x, y };
    toolbar.convert_point_to_screen(Some(&mut point));
    let anchor = if kind == "tabmenu" { MenuAnchorPosition::TOPLEFT } else { MenuAnchorPosition::TOPRIGHT };
    let mut model = model;
    window.show_menu(Some(&mut model), Some(&point), anchor);
}
