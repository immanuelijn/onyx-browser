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
    // Before Chromium starts: the lists are then ready when the first page asks for them.
    load_user_rules();
    std::thread::spawn(|| shields::load_lists(&ui_dir().join("lists")));
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), sandbox_info) != 1 {
        // Already running: the links went to that window (on_already_running_app_relaunch).
        let notified = get_exit_code() == sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_PROCESS_NOTIFIED as i32;
        return if notified { 0 } else { 1 };
    }
    store::load_stats();
    run_message_loop();
    store::save_stats();
    store::save_pending();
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
static INSTANCE: std::sync::OnceLock<(u32, std::fs::File, Option<Proxy>)> = std::sync::OnceLock::new();

struct Proxy {
    /// scheme://host:port for --proxy-server: the proxy itself, or the relay that logs in to it.
    server: String,
}

/// Takes the lowest free instance number (a number frees up when its window closes, even after a crash).
fn claim_instance() -> Option<()> {
    let dir = onyx_dir().join("instances");
    for n in 1..=99u32 {
        let lock_path = dir.join(n.to_string()).join("instance.lock");
        std::fs::create_dir_all(lock_path.parent()?).ok()?;
        let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path).ok()?;
        if lock.try_lock().is_ok() {
            let proxies = proxy_list();
            let proxy = (!proxies.is_empty()).then(|| {
                let line = &proxies[(n as usize - 1) % proxies.len()];
                let (server, _, user) = parse_proxy(line).expect("proxy_list keeps valid lines");
                let Some(user) = user else { return Proxy { server } };
                // The password comes from the system keyring; without it the proxy will refuse, and say so.
                let password = proxy_secrets().get(line).and_then(|(id, secret)| crate::passwords::unprotect_secret(*id, secret));
                let upstream = server.trim_start_matches("http://").to_string();
                match crate::proxy_relay::start(upstream, &user, password.as_deref().unwrap_or_default()) {
                    Ok(port) => Proxy { server: format!("http://127.0.0.1:{port}") },
                    Err(e) => {
                        eprintln!("Onyx: could not start the proxy login relay: {e}");
                        Proxy { server }
                    }
                }
            });
            return INSTANCE.set((n, lock, proxy)).ok();
        }
    }
    None
}

/// The instance number (None in the main window) and its proxy server.
pub fn instance() -> Option<(u32, Option<&'static str>)> {
    INSTANCE.get().map(|(n, _, proxy)| (*n, proxy.as_ref().map(|p| p.server.as_str())))
}

pub fn window_title() -> String {
    match instance() {
        Some((n, _)) => format!("Onyx — {}", instance_name().unwrap_or_else(|| format!("Instance {n}"))),
        None => "Onyx".into(),
    }
}

/// Starts another Onyx: a separate window with its own logins, cookies and history.
pub fn open_instance(link: Option<&str>) -> std::io::Result<()> {
    // Keep the switches Onyx was started with (not its links, nor a debugging port the new one can't share).
    let switches = std::env::args_os().skip(1).filter(|a| {
        let a = a.to_string_lossy(); // args() would panic on a file name that isn't UTF-8
        // --single-argument (Windows link launches) would swallow the instance switch as a link.
        a.starts_with("--") && !a.starts_with("--remote-debugging") && a != "--single-argument" && !a.starts_with(&format!("--{INSTANCE_SWITCH}"))
    });
    // From an AppImage, start the AppImage file again: the folder this Onyx runs from goes away when it closes.
    let exe = match std::env::var_os("APPIMAGE") {
        Some(appimage) if cfg!(target_os = "linux") => appimage.into(),
        _ => std::env::current_exe()?,
    };
    std::process::Command::new(exe).args(switches).arg(format!("--{INSTANCE_SWITCH}")).args(link).spawn().map(drop)
}

/// The proxies instances use, one per line in Onyx/proxies.txt (shared by every instance).
/// Lines carry no passwords: those are in the system keyring (see proxy_secrets).
pub fn proxy_list() -> Vec<String> {
    std::fs::read_to_string(onyx_dir().join("proxies.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| parse_proxy(line.trim()).is_some().then(|| line.trim().to_string()))
        .collect()
}

/// Proxy line -> (keyring id, what the system gave back: DPAPI's encrypted password on Windows, empty elsewhere).
fn proxy_secrets() -> std::collections::HashMap<String, (u64, String)> {
    store::load_from(&onyx_dir().join("proxy-secrets.json")).unwrap_or_default()
}

/// Saves the proxy list. `scheme://user:password@host:port` lines keep the password in the system keyring;
/// `scheme://user@host:port` keeps the password saved before. Returns the lines that weren't saved, and why.
pub fn set_proxy_list(text: &str) -> Vec<String> {
    let old = proxy_secrets();
    let (mut lines, mut secrets, mut bad) = (Vec::new(), std::collections::HashMap::new(), Vec::new());
    for entered in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (line, password) = split_password(entered);
        if lines.contains(&line) {
            continue; // listed twice
        }
        let Some((_, _, user)) = parse_proxy(&line) else {
            let reason = if !entered.starts_with("http://") && entered.contains('@') { "only http:// proxies can take a password" } else { "not a proxy" };
            bad.push(format!("{} ({reason})", line));
            continue;
        };
        let saved = match password {
            Some(password) => {
                let id = old.get(&line).map(|(id, _)| *id).unwrap_or_else(|| (1 << 63) | store::now() << 8 | lines.len() as u64);
                match crate::passwords::protect_secret(id, password) {
                    Ok(secret) => Some((id, secret)),
                    Err(e) => {
                        bad.push(format!("{line} ({e})"));
                        continue;
                    }
                }
            }
            None => old.get(&line).cloned(),
        };
        match (user.is_some(), saved) {
            (true, None) => bad.push(format!("{line} (add its password: scheme://user:password@host:port)")),
            (true, Some(saved)) => {
                secrets.insert(line.clone(), saved);
                lines.push(line);
            }
            (false, _) => lines.push(line),
        }
    }
    for (line, (id, _)) in &old {
        if !secrets.contains_key(line) {
            crate::passwords::forget_secret(*id);
        }
    }
    let dir = onyx_dir();
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join("proxies.txt"), lines.join("\n"))) {
        eprintln!("Onyx: could not save the proxies: {e}");
    }
    store::save_to(&dir.join("proxy-secrets.json"), &secrets);
    bad
}

/// "http://user:pw@host:1" -> ("http://user@host:1", Some("pw")). The password may hold ':' and '@'.
fn split_password(entered: &str) -> (String, Option<&str>) {
    let Some((scheme, rest)) = entered.split_once("://") else { return (entered.into(), None) };
    let Some((userinfo, hostport)) = rest.rsplit_once('@') else { return (entered.into(), None) };
    match userinfo.split_once(':') {
        Some((user, password)) if !password.is_empty() => (format!("{scheme}://{user}@{hostport}"), Some(password)),
        _ => (entered.into(), None),
    }
}

/// scheme://[user@]host:port -> (scheme://host:port, host, user). Only schemes Chromium's --proxy-server
/// takes, a username only for plain HTTP proxies (logged in to by proxy_relay), and nothing
/// that could add more switches or proxy rules.
fn parse_proxy(line: &str) -> Option<(String, String, Option<String>)> {
    let (scheme, rest) = line.split_once("://")?;
    let (user, hostport) = match rest.rsplit_once('@') {
        Some((user, hostport)) => (Some(user), hostport),
        None => (None, rest),
    };
    let (host, port) = hostport.rsplit_once(':')?;
    let user_ok = user.is_none_or(|u| {
        scheme == "http" && !u.is_empty() && u.chars().all(|c| c.is_ascii_alphanumeric() || "._-~%+!$".contains(c))
    });
    let ok = matches!(scheme, "http" | "https" | "socks4" | "socks5")
        && user_ok
        && !host.is_empty()
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':'))
        && port.parse::<u16>().is_ok_and(|p| p > 0);
    ok.then(|| (format!("{scheme}://{hostport}"), host.trim_matches(['[', ']']).to_string(), user.map(String::from)))
}

#[cfg(test)]
fn valid_proxy(line: &str) -> bool {
    parse_proxy(line).is_some()
}

#[cfg(test)]
#[test]
fn only_plain_proxies_are_accepted() {
    for ok in ["socks5://127.0.0.1:9050", "http://proxy.example.com:8080", "https://[::1]:443", "socks4://a-b.c:1080"] {
        assert!(valid_proxy(ok), "{ok}");
    }
    for bad in ["127.0.0.1:9050", "ftp://x:21", "socks5://u@x:1080", "http://u:pw@x:80", "http://x", "http://x:0", "http://x:80 --flag",
        "http://x:80;direct://", "socks5://x:99999", ""] {
        assert!(!valid_proxy(bad), "{bad}");
    }
}

#[cfg(test)]
#[test]
fn proxy_passwords_are_split_off() {
    assert_eq!(split_password("http://me:p@ss:w@proxy.io:8080"), ("http://me@proxy.io:8080".into(), Some("p@ss:w")));
    assert_eq!(split_password("http://me@proxy.io:8080"), ("http://me@proxy.io:8080".into(), None));
    assert_eq!(parse_proxy("http://me@[::1]:8080"), Some(("http://[::1]:8080".into(), "::1".into(), Some("me".into()))));
    assert!(parse_proxy("https://me@proxy.io:443").is_none() && parse_proxy("socks5://me@proxy.io:1080").is_none());
    assert!(valid_proxy("http://me@proxy.io:8080"));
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

    // Chromium's own default search engine is Google, and for Google it phones home when idle (AI-mode
    // eligibility, preconnects). Onyx searches from its own pages; tell Chromium its engine is DuckDuckGo.
    set("default_search_provider_data.template_url_data", value_create().inspect(|v| {
        if let Some(engine) = dictionary_value_create() {
            for (key, text) in [("short_name", "DuckDuckGo"), ("keyword", "duckduckgo.com"), ("url", "https://duckduckgo.com/?q={searchTerms}")] {
                engine.set_string(Some(&CefString::from(key)), Some(&CefString::from(text)));
            }
            v.set_dictionary(Some(&mut engine.clone()));
        }
    }));
    // No speculative connections to sites the user hasn't asked for (2 = never).
    set("net.network_prediction_options", int(2));
    set("search.suggest_enabled", value_create().inspect(|v| { v.set_bool(0); }));
    // Block third-party cookies; first-party cookies (logins) keep working.
    set("profile.cookie_controls_mode", int(1));
    // Don't reveal the local network address to sites through WebRTC.
    // Behind a proxy, WebRTC must not send anything around it (that would show the real IP).
    let behind_proxy = instance().is_some_and(|(_, proxy)| proxy.is_some());
    set("webrtc.ip_handling_policy", text(if behind_proxy { "disable_non_proxied_udp" } else { "default_public_interface_only" }));
}

/// Settings → "Play protected video (DRM)": a marker file, because this is read before any page exists.
pub fn drm_enabled() -> bool {
    onyx_dir().join("drm-on").exists()
}

pub fn set_drm(on: bool) {
    let marker = onyx_dir().join("drm-on");
    let _ = if on { std::fs::write(marker, "") } else { std::fs::remove_file(marker) };
}

/// The user's own blocked sites (Onyx/my-rules.txt), read at start.
pub fn load_user_rules() {
    let text = std::fs::read_to_string(onyx_dir().join("my-rules.txt")).unwrap_or_default();
    shields::set_user_rules(shields::parse_user_rules(&text));
}

pub fn save_user_rules(text: &str) {
    let sites = shields::parse_user_rules(text);
    let _ = std::fs::create_dir_all(onyx_dir());
    let _ = std::fs::write(onyx_dir().join("my-rules.txt"), sites.join("\n"));
    shields::set_user_rules(sites);
}

/// Names for instances (Onyx/instance-names.txt): line 1 names instance 1, and so on.
pub fn instance_names() -> Vec<String> {
    std::fs::read_to_string(onyx_dir().join("instance-names.txt")).unwrap_or_default().lines().map(|l| l.trim().to_string()).collect()
}

pub fn set_instance_names(text: &str) {
    let names: Vec<String> = text.lines().map(|l| l.trim().chars().filter(|c| !c.is_control()).take(24).collect()).collect();
    let _ = std::fs::create_dir_all(onyx_dir());
    let _ = std::fs::write(onyx_dir().join("instance-names.txt"), names.join("\n"));
}

/// This instance's name, if the user gave it one.
pub fn instance_name() -> Option<String> {
    let (n, _) = instance()?;
    instance_names().into_iter().nth(n as usize - 1).filter(|name| !name.is_empty())
}

/// Folders of unpacked extensions to load at start (Onyx/extensions.txt, one per line).
pub fn extension_list() -> Vec<String> {
    let text = std::fs::read_to_string(onyx_dir().join("extensions.txt")).unwrap_or_default();
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

/// Chromium's id for an extension: 32 letters a–p from the SHA-256 of its public key ("key" in the
/// manifest) or, for an unpacked extension without one, of its folder's full path.
fn extension_id(seed: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(seed)[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

/// (label, address) of each loaded extension's popup and options page.
pub fn extension_pages() -> Vec<(String, String)> {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let mut pages = Vec::new();
    for folder in extension_list() {
        let Ok(manifest) = std::fs::read_to_string(std::path::Path::new(&folder).join("manifest.json")) else { continue };
        let Ok(manifest) = serde_json::from_str::<serde_json::Value>(&manifest) else { continue };
        let key = manifest["key"].as_str().and_then(|k| BASE64_STANDARD.decode(k).ok());
        let id = match key {
            Some(key) => extension_id(&key),
            None => {
                let Ok(path) = std::fs::canonicalize(&folder) else { continue };
                // Chromium hashes the path as the system stores it: UTF-16 on Windows (without the \\?\ prefix), bytes elsewhere.
                #[cfg(windows)]
                let bytes: Vec<u8> = path.to_string_lossy().trim_start_matches(r"\\?\").encode_utf16().flat_map(u16::to_le_bytes).collect();
                #[cfg(not(windows))]
                let bytes: Vec<u8> = path.to_string_lossy().as_bytes().to_vec();
                extension_id(&bytes)
            }
        };
        // Names like "__MSG_name__" are translated inside the extension: show the folder's name then.
        let name = manifest["name"].as_str().filter(|n| !n.starts_with("__MSG_")).map(String::from)
            .unwrap_or_else(|| std::path::Path::new(&folder).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default());
        let popup = manifest["action"]["default_popup"].as_str().or(manifest["browser_action"]["default_popup"].as_str());
        let options = manifest["options_ui"]["page"].as_str().or(manifest["options_page"].as_str());
        for (what, page) in [("popup", popup), ("options", options)] {
            if let Some(page) = page.filter(|p| !p.contains("..") && !p.contains("://")) {
                pages.push((format!("{name} — {what}"), format!("chrome-extension://{id}/{}", page.trim_start_matches('/'))));
            }
        }
    }
    pages
}

/// Saves the extension folders; returns the lines that were left out, with the reason.
pub fn set_extension_list(text: &str) -> Vec<String> {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.contains(',') {
            bad.push(format!("{line}: the folder name can't contain a comma"));
        } else if !std::path::Path::new(line).join("manifest.json").is_file() {
            bad.push(format!("{line}: no manifest.json in this folder"));
        } else if !good.iter().any(|g| g == line) {
            good.push(line.to_string());
        }
    }
    let _ = std::fs::create_dir_all(onyx_dir());
    let _ = std::fs::write(onyx_dir().join("extensions.txt"), good.join("\n"));
    bad
}

wrap_app! {
    pub struct OnyxApp;

    impl App {
        /// Privacy switches, and an instance's proxy for all of its traffic.
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            let (true, Some(cmd)) = (process_type.is_none_or(|t| t.to_string().is_empty()), command_line) else { return };
            // Chromium's own background traffic (component updates, clock checks, reports to Google): off.
            // With DRM turned on in Settings, Chromium's component updater must run: it fetches Google's Widevine.
            let drm = drm_enabled();
            for switch in ["disable-background-networking", "disable-component-update", "disable-domain-reliability", "no-pings"] {
                if !(drm && switch.starts_with("disable-background") || drm && switch == "disable-component-update") {
                    cmd.append_switch(Some(&CefString::from(switch)));
                }
            }
            let mut off = String::from("NetworkTimeServiceQuerying");
            let extensions = extension_list();
            if !extensions.is_empty() {
                off.push_str(",DisableLoadExtensionCommandLineSwitch");
                cmd.append_switch_with_value(Some(&CefString::from("load-extension")), Some(&CefString::from(extensions.join(",").as_str())));
            }
            cmd.append_switch_with_value(Some(&CefString::from("disable-features")), Some(&CefString::from(off.as_str())));
            if let Some((_, Some(proxy))) = instance() {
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

#[test]
fn extension_ids_match_chromium() {
    // Chromium's own unit test value: the id of the path "test".
    assert_eq!(extension_id(b"test"), "jpignaibiiemhngfjkcpokkamffknabf");
}
