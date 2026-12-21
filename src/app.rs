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

    if cmd_line.has_switch(Some(&CefString::from(INSTANCE_SWITCH))) == 1 && claim_instance().is_none() {
        return 1;
    }
    migrate_old_profile();
    let profile = CefString::from(profile_dir().to_string_lossy().as_ref());
    let settings = Settings {
        // Linux's sandbox is built into Chromium (user namespaces, or chrome-sandbox); Windows and macOS need the feature.
        no_sandbox: (!(cfg!(feature = "sandbox") || cfg!(target_os = "linux"))) as _,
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
        // Already running: the links went to that window (on_already_running_app_relaunch).
        let notified = get_exit_code() == sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED as i32;
        return if notified { 0 } else { 1 };
    }
    store::load_stats();
    std::thread::spawn(|| shields::load_lists(&ui_dir().join("lists")));
    run_message_loop();
    store::save_stats();
    store::flush();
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
/// ~/Library/Application Support/Onyx/profile on macOS, ~/.local/share/Onyx/profile on Linux.
/// Ctrl+Alt+Q instances each get Onyx/instances/<n>/profile.
pub fn profile_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = TEST_PROFILE.lock().unwrap().clone() {
        return dir;
    }
    match INSTANCE.get() {
        Some((n, ..)) => onyx_dir().join("instances").join(n.to_string()).join("profile"),
        None => onyx_dir().join("profile"),
    }
}

fn onyx_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join("Library/Application Support/Onyx");
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("Onyx")
}

// ---------- Instances (Ctrl+Alt+Q) ----------

const INSTANCE_SWITCH: &str = "onyx-instance";

/// This process's instance: its number, the lock that keeps the number taken while it runs, and its proxy.
static INSTANCE: std::sync::OnceLock<(u32, std::fs::File, Option<String>)> = std::sync::OnceLock::new();

/// Takes the lowest free instance number (a number frees up when its window closes, even after a crash).
fn claim_instance() -> Option<()> {
    let dir = onyx_dir().join("instances");
    for n in 1..=99u32 {
        let lock_path = dir.join(n.to_string()).join("instance.lock");
        std::fs::create_dir_all(lock_path.parent()?).ok()?;
        let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).ok()?;
        if lock.try_lock().is_ok() {
            let proxies = proxy_list();
            let proxy = (!proxies.is_empty()).then(|| proxies[(n as usize - 1) % proxies.len()].clone());
            return INSTANCE.set((n, lock, proxy)).ok();
        }
    }
    None
}

/// The instance number (None in the main window) and its proxy.
pub fn instance() -> Option<(u32, Option<&'static str>)> {
    INSTANCE.get().map(|(n, _, proxy)| (*n, proxy.as_deref()))
}

pub fn window_title() -> String {
    match instance() {
        Some((n, _)) => format!("Onyx — Instance {n}"),
        None => "Onyx".into(),
    }
}

/// Starts another Onyx: a separate window with its own logins, cookies and history.
pub fn open_instance() -> std::io::Result<()> {
    // Keep the switches Onyx was started with (not its links, nor a debugging port the new one can't share).
    let switches = std::env::args().skip(1).filter(|a| {
        a.starts_with("--") && !a.starts_with("--remote-debugging") && !a.starts_with(&format!("--{INSTANCE_SWITCH}"))
    });
    std::process::Command::new(std::env::current_exe()?).args(switches).arg(format!("--{INSTANCE_SWITCH}")).spawn().map(drop)
}

/// The proxies instances use, one per line in Onyx/proxies.txt (shared by every instance).
pub fn proxy_list() -> Vec<String> {
    std::fs::read_to_string(onyx_dir().join("proxies.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| valid_proxy(line.trim()).then(|| line.trim().to_string()))
        .collect()
}

/// Saves the proxy list; returns the lines that aren't proxies Chromium can use.
pub fn set_proxy_list(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let bad = lines.iter().filter(|l| !valid_proxy(l)).map(|l| l.to_string()).collect();
    let good: Vec<&str> = lines.into_iter().filter(|l| valid_proxy(l)).collect();
    let path = onyx_dir().join("proxies.txt");
    if let Err(e) = std::fs::create_dir_all(onyx_dir()).and_then(|_| std::fs::write(path, good.join("\n"))) {
        eprintln!("Onyx: could not save the proxies: {e}");
    }
    bad
}

/// scheme://host:port, with a scheme Chromium's --proxy-server takes. No user:password (Chromium
/// can't take them on the command line) and nothing that could add more switches or rules.
fn valid_proxy(line: &str) -> bool {
    let Some((scheme, rest)) = line.split_once("://") else { return false };
    let Some((host, port)) = rest.rsplit_once(':') else { return false };
    matches!(scheme, "http" | "https" | "socks4" | "socks5")
        && !host.is_empty()
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':'))
        && port.parse::<u16>().is_ok_and(|p| p > 0)
}

#[cfg(test)]
#[test]
fn only_plain_proxies_are_accepted() {
    for ok in ["socks5://127.0.0.1:9050", "http://proxy.example.com:8080", "https://[::1]:443", "socks4://a-b.c:1080"] {
        assert!(valid_proxy(ok), "{ok}");
    }
    for bad in ["127.0.0.1:9050", "ftp://x:21", "http://user:pw@x:80", "http://x", "http://x:0", "http://x:80 --flag",
        "http://x:80;direct://", "socks5://x:99999", ""] {
        assert!(!valid_proxy(bad), "{bad}");
    }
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
    // Behind a proxy, WebRTC must not send anything around it (that would show the real IP).
    let behind_proxy = instance().is_some_and(|(_, proxy)| proxy.is_some());
    set("webrtc.ip_handling_policy", text(if behind_proxy { "disable_non_proxied_udp" } else { "default_public_interface_only" }));
}

wrap_app! {
    pub struct OnyxApp;

    impl App {
        /// An instance's proxy, for all of its traffic.
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let is_browser = process_type.is_none_or(|t| t.to_string().is_empty());
            if let (true, Some(cmd), Some((_, Some(proxy)))) = (is_browser, command_line, instance()) {
                cmd.append_switch_with_value(Some(&CefString::from("proxy-server")), Some(&CefString::from(proxy)));
            }
        }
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
            if let (Some(cmd), Ok(dir)) = (command_line_get_global(), std::env::current_dir()) {
                let urls = browser::launch_urls(&cmd, &dir);
                browser::with(|s| s.launch_urls = urls);
            }
            browser::open_window();
        }

        /// Onyx is already open with this profile: Chromium forwards the new launch here
        /// instead of starting a second copy, so its links open as tabs in this window.
        fn on_already_running_app_relaunch(&self, command_line: Option<&mut CommandLine>, current_directory: Option<&CefString>) -> std::os::raw::c_int {
            let dir = PathBuf::from(current_directory.map(|d| d.to_string()).unwrap_or_default());
            let urls = command_line.map(|cmd| browser::launch_urls(cmd, &dir)).unwrap_or_default();
            browser::relaunched(urls);
            1
        }
    }
}
