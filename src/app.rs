//! Process startup: CEF settings, privacy preferences, then the first window.

use crate::{browser, renderer, shields, store};
use cef::*;
use std::path::PathBuf;

/// Entry point for every Onyx process (browser, renderer, GPU...). Returns the exit code.
pub fn run(args: &args::Args, sandbox_info: *mut u8) -> i32 {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let Some(cmd_line) = args.as_cmd_line() else { return 1 };
    let is_browser_process = cmd_line.has_switch(Some(&CefString::from("type"))) != 1;

    let mut app = OnyxApp::new();
    let code = execute_process(Some(args.as_main_args()), Some(&mut app), sandbox_info);
    if !is_browser_process {
        return code;
    }

    migrate_old_profile();
    let profile = CefString::from(profile_dir().to_string_lossy().as_ref());
    let settings = Settings {
        no_sandbox: (!cfg!(feature = "sandbox")) as _,
        // Dark default for every browser view, so opening/closing/switching tabs never flashes white.
        background_color: 0xFF0B0B0D,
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
    store::load_stats();
    std::thread::spawn(|| shields::load_lists(&ui_dir().join("lists")));
    run_message_loop();
    store::save_stats();
    shutdown();
    0
}

/// Onyx used to be called TP: keep the user's logins, settings and wallpaper from TP's folder.
fn migrate_old_profile() {
    let Some(new) = profile_dir().parent().map(PathBuf::from) else { return };
    let old = new.with_file_name("TP");
    if !new.exists() && old.join("profile").exists() {
        if let Err(e) = std::fs::rename(&old, &new) {
            eprintln!("Onyx: could not move the old TP profile: {e}");
        }
    }
}

/// Logins, cookies, cache: %LOCALAPPDATA%\Onyx\profile on Windows,
/// ~/Library/Application Support/Onyx/profile on macOS.
pub fn profile_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = TEST_PROFILE.lock().unwrap().clone() {
        return dir;
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join("Library/Application Support/Onyx/profile");
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("Onyx").join("profile")
}

#[cfg(test)]
#[test]
fn ui_dir_has_no_dot_dot() {
    assert!(!ui_dir().components().any(|c| c == std::path::Component::ParentDir));
}

#[cfg(test)]
static TEST_PROFILE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub fn set_profile_dir_for_tests(dir: PathBuf) {
    *TEST_PROFILE.lock().unwrap() = Some(dir);
}

/// Onyx's own pages (toolbar, new tab, settings...) and filter lists, shipped next to Onyx.exe
/// (in Onyx.app/Contents/Resources on macOS).
pub fn ui_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    // No "..": Chromium reports page URLs without it, and is_ui_url compares against this path.
    #[cfg(target_os = "macos")]
    let dir = exe.parent().and_then(|macos| macos.parent()).map(|contents| contents.join("Resources/ui"));
    #[cfg(not(target_os = "macos"))]
    let dir = exe.parent().map(|p| p.join("ui"));
    dir.unwrap_or_else(|| PathBuf::from("ui"))
}

pub fn downloads_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir)
}

/// Applied to the normal profile and to each private-tabs session.
pub fn set_privacy_prefs(context: &RequestContext) {
    let set = |name: &str, value: Option<Value>| {
        let Some(mut value) = value else { return };
        let n = CefString::from(name);
        // Not CefString::default(): that is a null pointer, and CEF refuses to set a pref without an error buffer.
        let mut error = CefString::from("");
        if context.set_preference(Some(&n), Some(&mut value), Some(&mut error)) == 0 {
            eprintln!("Onyx: could not set {name}: {error}");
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
    pub struct OnyxApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(OnyxBrowserProcessHandler::new())
        }
        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(renderer::OnyxRenderer::new())
        }
    }
}

wrap_browser_process_handler! {
    struct OnyxBrowserProcessHandler;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            if let Some(context) = request_context_get_global_context() {
                set_privacy_prefs(&context);
            }
            browser::open_window();
        }
    }
}
