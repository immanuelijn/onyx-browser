//! Settings → "Make Onyx your default browser". Only on request: Onyx never asks on its own.
//! Onyx is offered only for web links (http, https): it doesn't open local HTML files.

/// Windows: registers Onyx as a browser for this user, then opens Windows' Default apps page,
/// where the user picks it (Windows lets no app make itself the default).
#[cfg(windows)]
pub fn make_default() -> Result<&'static str, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};

    let wide = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
    let set = |key: &str, name: &str, value: &str| -> Result<(), String> {
        let (key, data) = (wide(key), wide(value));
        let name = (!name.is_empty()).then(|| wide(name));
        let name_ptr = name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr());
        // SAFETY: every pointer is a live, NUL-terminated UTF-16 buffer; the size includes the NUL.
        let err = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name_ptr, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) };
        if err == 0 { Ok(()) } else { Err(format!("Couldn't register Onyx with Windows (error {err})")) }
    };

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let icon = crate::app::ui_dir().join("icon.ico").display().to_string();
    let exe = exe.display().to_string();
    // --single-argument: the whole link is one argument, so a crafted link can't add switches.
    let open_link = format!("\"{exe}\" --single-argument %1");
    let app = r"Software\Clients\StartMenuInternet\Onyx";
    let caps = format!(r"{app}\Capabilities");
    set(r"Software\Classes\OnyxURL", "", "Onyx web page")?;
    set(r"Software\Classes\OnyxURL\DefaultIcon", "", &icon)?;
    set(r"Software\Classes\OnyxURL\shell\open\command", "", &open_link)?;
    set(app, "", "Onyx")?;
    set(&format!(r"{app}\DefaultIcon"), "", &icon)?;
    set(&format!(r"{app}\shell\open\command"), "", &format!("\"{exe}\""))?;
    set(&caps, "ApplicationName", "Onyx")?;
    set(&caps, "ApplicationDescription", "Private web browser")?;
    set(&caps, "ApplicationIcon", &icon)?;
    set(&format!(r"{caps}\URLAssociations"), "http", "OnyxURL")?;
    set(&format!(r"{caps}\URLAssociations"), "https", "OnyxURL")?;
    set(r"Software\RegisteredApplications", "Onyx", &caps)?;
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:defaultapps?registeredAppUser=Onyx")
        .spawn()
        .map_err(|e| format!("Couldn't open Windows Settings: {e}"))?;
    Ok("In the Settings window that opened, choose Onyx as your web browser")
}

/// Linux: makes Onyx's app-launcher entry (added by install.sh) the handler for web links.
#[cfg(target_os = "linux")]
pub fn make_default() -> Result<&'static str, String> {
    const DESKTOP: &str = "onyx-browser.desktop";
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let data = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| home.map(|h| h.join(".local/share")));
    let installed = data.map(|d| d.join("applications").join(DESKTOP)).is_some_and(|p| p.exists())
        || std::path::Path::new("/usr/share/applications").join(DESKTOP).exists();
    if !installed {
        return Err("Install Onyx with its install.sh first, so your desktop knows where to find it".into());
    }
    let status = std::process::Command::new("xdg-mime")
        .args(["default", DESKTOP, "x-scheme-handler/http", "x-scheme-handler/https"])
        .status()
        .map_err(|_| "Couldn't run xdg-mime: install xdg-utils".to_string())?;
    if status.success() { Ok("Onyx is now your default browser") } else { Err("xdg-mime couldn't set Onyx as the default browser".into()) }
}

/// shortcut: macOS sends links as Apple Events, which Onyx doesn't handle yet; the button is hidden there.
#[cfg(not(any(windows, target_os = "linux")))]
pub fn make_default() -> Result<&'static str, String> {
    Err("Setting Onyx as the default browser isn't available on this system yet".into())
}
