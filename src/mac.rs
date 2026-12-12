//! macOS only: the NSApplication that CEF requires, and the menu bar (Quit, Hide, and the
//! Edit menu that makes Cmd+C / Cmd+V / Cmd+Z work in pages).

use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, extern_methods, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::{NSApp, NSApplication, NSEvent, NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use std::cell::Cell;

#[derive(Default)]
pub struct OnyxApplicationIvars {
    handling_send_event: Cell<Bool>,
}

define_class!(
    /// CEF needs NSApp to implement CefAppProtocol, or it crashes on the first event.
    #[unsafe(super(NSApplication))]
    #[ivars = OnyxApplicationIvars]
    pub struct OnyxApplication;

    impl OnyxApplication {
        #[unsafe(method(sendEvent:))]
        unsafe fn send_event(&self, event: &NSEvent) {
            let was = self.ivars().handling_send_event.replace(Bool::YES);
            let _: () = msg_send![super(self), sendEvent: event];
            self.ivars().handling_send_event.set(was);
        }

        /// Cmd+Q, Dock → Quit, logout: close the window the normal way (saves its size and
        /// the session); Onyx quits when the last browser is gone. Cocoa's own terminate:
        /// would exit() without letting Chromium shut down.
        #[unsafe(method(terminate:))]
        unsafe fn terminate(&self, _sender: Option<&AnyObject>) {
            crate::browser::command("closewin", None);
        }
    }

    unsafe impl CrAppControlProtocol for OnyxApplication {
        #[unsafe(method(setHandlingSendEvent:))]
        unsafe fn set_handling_send_event(&self, handling: Bool) {
            self.ivars().handling_send_event.set(handling);
        }
    }

    unsafe impl CrAppProtocol for OnyxApplication {
        #[unsafe(method(isHandlingSendEvent))]
        unsafe fn is_handling_send_event(&self) -> Bool {
            self.ivars().handling_send_event.get()
        }
    }

    unsafe impl CefAppProtocol for OnyxApplication {}
);

impl OnyxApplication {
    extern_methods! {
        #[unsafe(method(sharedApplication))]
        fn shared_application() -> Retained<Self>;
    }
}

/// Call first thing in the browser process, before CEF starts.
pub fn init() {
    let mtm = MainThreadMarker::new().expect("Onyx must start on the main thread");
    let _ = OnyxApplication::shared_application();
    let app = NSApp(mtm);
    assert!(app.isKindOfClass(OnyxApplication::class()), "NSApp was created before Onyx's");

    let bar = NSMenu::new(mtm);
    let app_menu = menu(mtm, "Onyx", &[
        ("Hide Onyx", Some(sel!(hide:)), "h"),
        ("", None, ""),
        ("Quit Onyx", Some(sel!(terminate:)), "q"),
    ]);
    // Chromium's page views answer these standard actions, so they reach the focused page or field.
    let edit_menu = menu(mtm, "Edit", &[
        ("Undo", Some(sel!(undo:)), "z"),
        ("Redo", Some(sel!(redo:)), "Z"),
        ("", None, ""),
        ("Cut", Some(sel!(cut:)), "x"),
        ("Copy", Some(sel!(copy:)), "c"),
        ("Paste", Some(sel!(paste:)), "v"),
        ("Select All", Some(sel!(selectAll:)), "a"),
    ]);
    for sub in [app_menu, edit_menu] {
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&sub));
        bar.addItem(&holder);
    }
    app.setMainMenu(Some(&bar));
}

/// A menu from (title, action, key) rows; an empty title is a separator.
fn menu(mtm: MainThreadMarker, title: &str, rows: &[(&str, Option<Sel>, &str)]) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    for (label, action, key) in rows {
        let item = if label.is_empty() {
            NSMenuItem::separatorItem(mtm)
        } else {
            unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(label),
                    *action,
                    &NSString::from_str(key),
                )
            }
        };
        menu.addItem(&item);
    }
    menu
}
