//! Process startup: CEF settings, privacy preferences, then the first window.

use crate::{browser, shields};
use cef::*;
use std::path::PathBuf;

/// Entry point for every TP process (browser, renderer, GPU...). Returns the exit code.
pub fn run(args: &args::Args, sandbox_info: *mut u8) -> i32 {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let Some(cmd_line) = args.as_cmd_line() else { return 1 };
    let is_browser_process = cmd_line.has_switch(Some(&CefString::from("type"))) != 1;

    let mut app = TpApp::new();
    let code = execute_process(Some(args.as_main_args()), Some(&mut app), sandbox_info);
    if !is_browser_process {
        return code;
    }

    let profile = CefString::from(profile_dir().to_string_lossy().as_ref());
    let settings = Settings {
        no_sandbox: (!cfg!(feature = "sandbox")) as _,
        root_cache_path: profile.clone(),
        cache_path: profile,
        persist_session_cookies: 1, // stay logged in across restarts
        // Debug builds log warnings to stderr; release builds keep no logs.
        log_severity: if cfg!(debug_assertions) { LogSeverity::WARNING } else { LogSeverity::DISABLE },
        ..Default::default()
    };
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox_info) != 1 {
        return 1;
    }
    std::thread::spawn(|| shields::load_lists(&ui_dir().join("lists")));
    run_message_loop();
    shutdown();
    0
}

/// Logins, cookies, cache: %LOCALAPPDATA%\TP\profile on Windows.
pub fn profile_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("TP").join("profile")
}

/// TP's own pages (toolbar, new tab, warnings) and filter lists, shipped next to TP.exe.
pub fn ui_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("ui")))
        .unwrap_or_else(|| PathBuf::from("ui"))
}

pub fn downloads_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir)
}

fn set_privacy_prefs() {
    let Some(context) = request_context_get_global_context() else { return };
    let set = |name: &str, value: Option<Value>| {
        let Some(mut value) = value else { return };
        let n = CefString::from(name);
        // Not CefString::default(): that is a null pointer, and CEF refuses to set a pref without an error buffer.
        let mut error = CefString::from("");
        if context.set_preference(Some(&n), Some(&mut value), Some(&mut error)) == 0 {
            eprintln!("TP: could not set {name}: {error}");
        }
    };
    let int = |n| value_create().inspect(|v| { v.set_int(n); });
    let text = |s: &str| value_create().inspect(|v| { v.set_string(Some(&CefString::from(s))); });

    // Block third-party cookies; first-party cookies (logins) keep working.
    set("profile.cookie_controls_mode", int(1));
    // Don't reveal the local network address to sites through WebRTC.
    set("webrtc.ip_handling_policy", text("default_public_interface_only"));
}

wrap_app! {
    pub struct TpApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(TpBrowserProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    struct TpBrowserProcessHandler;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            set_privacy_prefs();
            browser::open_window();
        }
    }
}
