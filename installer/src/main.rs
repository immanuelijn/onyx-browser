// Onyx Setup: an animated setup window (ui.html in the system web view: WebView2 on Windows,
// WebKit on macOS) around install.rs. Without a web view it installs without a window.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]

mod install;

#[cfg(any(windows, target_os = "macos"))]
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::WindowBuilder,
};
#[cfg(any(windows, target_os = "macos"))]
use wry::WebViewBuilder;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PAGE: &str = include_str!("../ui.html");
const ICON: &[u8] = include_bytes!("../../ui/icon.png");

#[cfg(any(windows, target_os = "macos"))]
enum Ui {
    /// JavaScript for the page.
    Run(String),
    Drag,
    Minimize,
    Quit,
}

/// Onyx triggers this on exit ("--silent") to apply a staged update with no window: wait for Onyx
/// to finish closing, install in place (keeping data), and don't relaunch — the user reopens. Any
/// failure leaves the previous version in place.
fn silent_update() {
    // Never close Onyx from here: another window or instance may be in use, and the one that
    // started this is still saving. If it's still running after a minute, update another time.
    for _ in 0..240 {
        if !install::onyx_running() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if install::onyx_running() {
        return;
    }
    if let Err(e) = install::install(&|_, _| {}, false) {
        eprintln!("Onyx silent update failed: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    if std::env::args().any(|a| a == "--silent") {
        return silent_update();
    }
    install_without_window();
}

/// No web view (or no window system): install, then start Onyx.
fn install_without_window() {
    if let Err(e) = install::install(&|_, what| eprintln!("{what}"), false).and_then(|_| install::open_onyx()) {
        eprintln!("Onyx setup failed: {e}");
        std::process::exit(1);
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    if std::env::args().any(|a| a == "--silent") {
        return silent_update();
    }
    let event_loop = EventLoopBuilder::<Ui>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Onyx Setup")
        .with_inner_size(LogicalSize::new(900.0, 580.0))
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_visible(false);
    #[cfg(windows)]
    let window = window.with_window_icon(tao::platform::windows::IconExtWindows::from_resource(1, None).ok());
    #[cfg(windows)]
    let window = tao::platform::windows::WindowBuilderExtWindows::with_undecorated_shadow(window, false);
    let window = window
        .build(&event_loop)
        .expect("could not open a window");
    if let Some(monitor) = window.current_monitor() {
        // Centered on the screen it opens on.
        let (screen, size) = (monitor.size(), window.outer_size());
        let origin = monitor.position();
        window.set_outer_position(tao::dpi::PhysicalPosition::new(
            origin.x + (screen.width as i32 - size.width as i32) / 2,
            origin.y + (screen.height as i32 - size.height as i32) / 2,
        ));
    }

    let page = PAGE
        .replace("{{VERSION}}", VERSION)
        .replace("{{DEST}}", &html_escape(&install::destination_label()))
        // null: not installed; "": installed, version unknown.
        .replace("{{INSTALLED}}", &install::installed_version().map_or("null".into(), |v| js_string(&v)))
        .replace("{{ICON}}", &format!("data:image/png;base64,{}", base64(ICON)));
    let ipc = proxy.clone();
    let webview = WebViewBuilder::new()
        .with_html(page)
        .with_transparent(true)
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |request| handle(request.body(), &ipc))
        .build(&window);
    let webview = match webview {
        Ok(webview) => webview,
        Err(e) => {
            // No WebView2 on this PC: install without the window, then start Onyx.
            eprintln!("Onyx setup: no web view ({e}); installing without a window");
            return install_without_window();
        }
    };
    window.set_visible(true);

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Ui::Run(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(Ui::Drag) => {
                let _ = window.drag_window();
            }
            Event::UserEvent(Ui::Minimize) => window.set_minimized(true),
            Event::UserEvent(Ui::Quit) | Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}

/// Messages from ui.html (window.ipc.postMessage).
#[cfg(any(windows, target_os = "macos"))]
fn handle(message: &str, ui: &EventLoopProxy<Ui>) {
    let send = |js: String| {
        let _ = ui.send_event(Ui::Run(js));
    };
    match message {
        "drag" => {
            let _ = ui.send_event(Ui::Drag);
        }
        "min" => {
            let _ = ui.send_event(Ui::Minimize);
        }
        "close" => {
            let _ = ui.send_event(Ui::Quit);
        }
        "install" | "install-closing-onyx" | "reinstall" | "reinstall-closing-onyx" => {
            let ui = ui.clone();
            let closing = message.ends_with("-closing-onyx");
            let erase = message.starts_with("reinstall");
            std::thread::spawn(move || {
                let send = |js: String| {
                    let _ = ui.send_event(Ui::Run(js));
                };
                if !closing && install::onyx_running() {
                    return send("setup.needsClose()".into());
                }
                if closing {
                    if let Err(e) = install::close_onyx() {
                        return send(format!("setup.failed({})", js_string(&e)));
                    }
                }
                let result = install::install(&|done, what| send(format!("setup.progress({done:.4}, {})", js_string(what))), erase);
                send(match result {
                    Ok(()) => "setup.done()".into(),
                    Err(e) => format!("setup.failed({})", js_string(&e)),
                });
            });
        }
        "open" => match install::open_onyx() {
            Ok(()) => {
                let _ = ui.send_event(Ui::Quit);
            }
            Err(e) => send(format!("setup.failed({})", js_string(&e))),
        },
        _ => {}
    }
}

/// A JavaScript string literal (JSON is valid JavaScript).
fn js_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003c"), // never closes a script tag
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(js_string("a\"b\\c\n</script>"), r#""a\"b\\c\u000a\u003c/script>""#);
    }
}
