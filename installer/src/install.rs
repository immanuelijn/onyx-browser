//! What setup actually does: close a running Onyx, unpack the new version, add shortcuts.
//! Windows: %LOCALAPPDATA%\Programs\Onyx (no admin rights). macOS: /Applications/Onyx.app,
//! or ~/Applications when /Applications isn't writable. The profile (logins, settings) is
//! kept elsewhere and only erased by a clean reinstall, which the user confirms first.

use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
};

/// Built by package.sh / build-mac.sh: Windows: the app/ folder; macOS: Onyx.app.
const PAYLOAD: &[u8] = include_bytes!("../payload.zip");

/// Where Onyx goes on this computer.
pub fn destination() -> PathBuf {
    if cfg!(target_os = "macos") {
        let apps = PathBuf::from("/Applications");
        let writable = fs::metadata(&apps).is_ok_and(|m| !m.permissions().readonly())
            && fs::File::create(apps.join(".onyx-setup-test")).map(|_| fs::remove_file(apps.join(".onyx-setup-test"))).is_ok();
        let base = if writable { apps } else { home().join("Applications") };
        base.join("Onyx.app")
    } else {
        local_app_data().join("Programs").join("Onyx")
    }
}

/// The home folder, only if it's a full path (an empty or relative one would make setup work in
/// whatever folder it was started from).
fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_default()
}

/// %LOCALAPPDATA%, or the usual place under the home folder; empty if neither is a full path.
fn local_app_data() -> PathBuf {
    let home = home();
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| (!home.as_os_str().is_empty()).then(|| home.join("AppData").join("Local")))
        .unwrap_or_default()
}

/// Refuses to work on a folder that isn't a full path below the user's own folders.
fn check_folder(dir: &Path) -> Result<(), String> {
    if dir.is_absolute() && dir.components().count() >= 3 {
        Ok(())
    } else {
        Err(format!("Setup couldn't find your user folders (got \"{}\"). Sign out and in again, then run setup again.", dir.display()))
    }
}

/// The path shown on the first screen, with the home folder shortened to ~.
pub fn destination_label() -> String {
    let dest = destination();
    match dest.strip_prefix(home()) {
        Ok(rest) if !home().as_os_str().is_empty() => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        _ => dest.display().to_string(),
    }
}

/// Is an Onyx from the destination (or the old TP) running?
pub fn onyx_running() -> bool {
    #[cfg(windows)]
    return !win::onyx_processes(false).is_empty();
    #[cfg(not(windows))]
    Command::new("pgrep").args(["-f", "Onyx.app/Contents/MacOS/Onyx"]).output().is_ok_and(|o| o.status.success())
}

/// Closes Onyx. Unsaved form text in open tabs is lost, which the screen says before asking.
pub fn close_onyx() -> Result<(), String> {
    #[cfg(windows)]
    {
        win::onyx_processes(true);
        for _ in 0..20 {
            if !onyx_running() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        Err("Onyx could not be closed. Restart your computer, then run setup again.".into())
    }
    #[cfg(not(windows))]
    {
        // Ask nicely first, so Onyx saves its session; then make sure.
        let _ = Command::new("osascript").args(["-e", "tell application \"Onyx\" to quit"]).status();
        for _ in 0..20 {
            if !onyx_running() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        let _ = Command::new("pkill").args(["-f", "Onyx.app/Contents/MacOS/Onyx"]).status();
        std::thread::sleep(std::time::Duration::from_secs(1));
        if onyx_running() { Err("Onyx could not be closed. Quit it from the Dock, then try again.".into()) } else { Ok(()) }
    }
}

/// The installed Onyx's version: None if Onyx isn't installed, "" if it is but its version is
/// unknown (Windows installs from before 1.0.1 didn't record it).
pub fn installed_version() -> Option<String> {
    let dest = destination();
    if cfg!(target_os = "macos") {
        let plist = fs::read_to_string(dest.join("Contents/Info.plist")).ok()?;
        Some(plist_string(&plist, "CFBundleShortVersionString").unwrap_or_default())
    } else {
        dest.join("Onyx.exe").exists().then(|| fs::read_to_string(dest.join(VERSION_FILE)).unwrap_or_default().trim().to_string())
    }
}

const VERSION_FILE: &str = "version.txt";

fn plist_string(plist: &str, key: &str) -> Option<String> {
    let after = &plist[plist.find(&format!("<key>{key}</key>"))?..];
    let start = after.find("<string>")? + "<string>".len();
    Some(after[start..start + after[start..].find("</string>")?].trim().to_string())
}

/// Logins, settings, history, bookmarks and the cache: what a clean reinstall erases.
fn data_dir() -> PathBuf {
    if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support").join("Onyx")
    } else {
        local_app_data().join("Onyx")
    }
}

fn erase_data() -> Result<(), String> {
    let dir = data_dir();
    check_folder(&dir)?;
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("Couldn't erase Onyx's data in {}: {e}", dir.display()))?;
    }
    // macOS keeps saved passwords in the Keychain, one item per login.
    #[cfg(target_os = "macos")]
    for _ in 0..10_000 {
        let gone = Command::new("security").args(["delete-generic-password", "-s", "Onyx saved password"]).output();
        if !gone.is_ok_and(|o| o.status.success()) {
            break;
        }
    }
    Ok(())
}

/// Unpacks Onyx. `report(fraction, what)` is called as files are written. `erase` also deletes
/// the user's data first (a clean reinstall).
pub fn install(report: &dyn Fn(f64, &str), erase: bool) -> Result<(), String> {
    let dest = destination();
    check_folder(&dest)?;
    report(0.0, "Getting ready");
    if erase {
        erase_data()?;
    }
    // Unpack next to the old version and swap at the end: a full disk, a locked file or closing
    // setup halfway leaves the old Onyx working.
    let beside = |suffix: &str| {
        let mut name = dest.file_name().unwrap_or_default().to_owned();
        name.push(suffix);
        dest.with_file_name(name)
    };
    let (staging, old) = (beside(".new"), beside(".old"));
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_dir_all(&old);
    fs::create_dir_all(&staging).map_err(|e| format!("Couldn't create {}: {e}", staging.display()))?;

    unpack(PAYLOAD, &staging, &|done, name| report(0.02 + done * 0.9, name)).map_err(|e| format!("Couldn't unpack Onyx: {e}"))?;

    if cfg!(windows) {
        fs::write(staging.join(VERSION_FILE), env!("CARGO_PKG_VERSION")).map_err(|e| format!("Couldn't write {VERSION_FILE}: {e}"))?;
    }
    if dest.exists() {
        fs::rename(&dest, &old).map_err(|e| format!("Couldn't replace the old version in {} (is Onyx still open?): {e}", dest.display()))?;
    }
    if let Err(e) = fs::rename(&staging, &dest) {
        let _ = fs::rename(&old, &dest); // put the old version back
        return Err(format!("Couldn't put the new version in {}: {e}", dest.display()));
    }
    let _ = fs::remove_dir_all(&old);

    report(0.94, "Adding shortcuts");
    finish(&dest)?;
    report(1.0, "Done");
    Ok(())
}

/// Writes every entry of the zip under `dest`, keeping symlinks and Unix permissions
/// (the macOS framework needs both).
fn unpack(zip: &[u8], dest: &Path, report: &dyn Fn(f64, &str)) -> io::Result<()> {
    let mut archive = zip::ZipArchive::new(io::Cursor::new(zip)).map_err(io::Error::other)?;
    let total: u64 = (0..archive.len()).filter_map(|i| archive.by_index_raw(i).ok().map(|f| f.size())).sum::<u64>().max(1);
    let mut written = 0u64;
    let mut last = 0.0;
    let count = archive.len();
    for i in 0..count {
        let mut entry = archive.by_index(i).map_err(io::Error::other)?;
        // enclosed_name refuses ../ and absolute paths, so nothing lands outside dest.
        let Some(rel) = entry.enclosed_name() else { continue };
        let path = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if entry.is_symlink() {
            let mut target = String::new();
            entry.read_to_string(&mut target)?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&target, &path)?;
            #[cfg(not(unix))]
            let _ = target; // Windows builds have no symlinks in them
            continue;
        }
        let mut out = fs::File::create(&path)?;
        io::copy(&mut entry, &mut out)?;
        out.flush()?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(mode & 0o777))?;
        }
        written += entry.size();
        let done = written as f64 / total as f64;
        if done - last > 0.004 || i + 1 == count {
            last = done;
            report(done, &rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn finish(dest: &Path) -> Result<(), String> {
    // Desktop and Start-menu shortcuts; TP's old program files and shortcuts go. TP's profile
    // (%LOCALAPPDATA%\TP) is moved by Onyx itself on first start.
    let start_menu = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Microsoft\\Windows\\Start Menu\\Programs"));
    let dirs: Vec<PathBuf> = [win::desktop(), start_menu].into_iter().flatten().collect();
    if dirs.is_empty() {
        return Err("Onyx is installed, but its shortcuts couldn't be added: no Desktop or Start menu folder".into());
    }
    for dir in dirs {
        let _ = fs::remove_file(dir.join("TP.lnk"));
        let fail = |e: &dyn std::fmt::Display| format!("Onyx is installed, but its shortcuts couldn't be added: {e}");
        let mut link = mslnk::ShellLink::new(dest.join("Onyx.exe")).map_err(|e| fail(&e))?;
        link.set_working_dir(Some(dest.display().to_string()));
        link.set_icon_location(Some(dest.join("ui\\icon.ico").display().to_string()));
        link.set_name(Some("Onyx private browser".into()));
        link.create_lnk(dir.join("Onyx.lnk")).map_err(|e| fail(&e))?;
    }
    if let Some(old) = Some(local_app_data().join("Programs").join("TP")).filter(|p| p.is_absolute()) {
        for entry in fs::read_dir(&old).into_iter().flatten().flatten().filter(|e| e.file_name() != "profile") {
            let _ = if entry.path().is_dir() { fs::remove_dir_all(entry.path()) } else { fs::remove_file(entry.path()) };
        }
        let _ = fs::remove_dir(&old); // only if now empty
    }
    Ok(())
}

/// Windows calls setup needs.
#[cfg(windows)]
mod win {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::{
            Com::CoTaskMemFree,
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            Threading::{OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE},
        },
        UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath},
    };

    /// Process ids of Onyx (or the old TP) running from where setup installs; `kill` ends them.
    pub fn onyx_processes(kill: bool) -> Vec<u32> {
        let folders: Vec<String> = [Some(super::destination()), Some(super::local_app_data().join("Programs").join("TP"))]
            .into_iter()
            .flatten()
            .map(|p| format!("{}\\", p.display()).to_lowercase())
            .collect();
        let mut found = Vec::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot.is_null() || snapshot as isize == -1 {
                return found;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            while more {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | if kill { PROCESS_TERMINATE } else { 0 }, 0, entry.th32ProcessID);
                if !process.is_null() {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0 {
                        let path = OsString::from_wide(&buf[..len as usize]).to_string_lossy().to_lowercase();
                        if folders.iter().any(|f| path.starts_with(f)) {
                            found.push(entry.th32ProcessID);
                            if kill {
                                TerminateProcess(process, 1);
                            }
                        }
                    }
                    CloseHandle(process);
                }
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        found
    }

    /// The Desktop folder (which OneDrive may have moved).
    pub fn desktop() -> Option<PathBuf> {
        unsafe {
            let mut path = std::ptr::null_mut();
            if SHGetKnownFolderPath(&FOLDERID_Desktop, 0, std::ptr::null_mut(), &mut path) != 0 {
                return None;
            }
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            let result = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(path, len)));
            CoTaskMemFree(path as *const _);
            Some(result)
        }
    }
}

#[cfg(not(windows))]
fn finish(dest: &Path) -> Result<(), String> {
    // Onyx was unpacked by setup, not downloaded, so macOS has no reason to hold it back;
    // clear the flag anyway in case the folder inherited it.
    let _ = Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(dest).status();
    Ok(())
}

/// Starts the installed Onyx.
pub fn open_onyx() -> Result<(), String> {
    let dest = destination();
    let result = if cfg!(windows) {
        Command::new(dest.join("Onyx.exe")).current_dir(&dest).spawn()
    } else {
        Command::new("open").arg(&dest).spawn()
    };
    result.map(|_| ()).map_err(|e| format!("Couldn't start Onyx: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_relative_or_shallow_folders() {
        assert!(check_folder(Path::new("Onyx")).is_err());
        assert!(check_folder(Path::new("Programs/Onyx")).is_err());
        #[cfg(unix)]
        {
            assert!(check_folder(Path::new("/Onyx")).is_err());
            assert!(check_folder(Path::new("/home/a/Onyx")).is_ok());
        }
    }

    #[test]
    fn reads_the_version_from_info_plist() {
        let plist = "<dict>\n  <key>CFBundleName</key><string>Onyx</string>\n  <key>CFBundleShortVersionString</key><string>1.0.1</string>\n</dict>";
        assert_eq!(plist_string(plist, "CFBundleShortVersionString").as_deref(), Some("1.0.1"));
        assert_eq!(plist_string(plist, "Missing"), None);
    }

    #[test]
    fn unpacks_files_dirs_and_symlinks() {
        let mut buf = io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            zip.add_directory("a/", opts).unwrap();
            zip.start_file("a/run", opts).unwrap();
            zip.write_all(b"hello").unwrap();
            zip.add_symlink("a/link", "run", opts).unwrap();
            zip.start_file("../evil", opts).unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }
        let dir = std::env::temp_dir().join(format!("onyx-setup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let calls = std::cell::Cell::new(0);
        unpack(buf.get_ref(), &dir.join("out"), &|_, _| calls.set(calls.get() + 1)).unwrap();
        assert_eq!(fs::read(dir.join("out/a/run")).unwrap(), b"hello");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(dir.join("out/a/run")).unwrap().permissions().mode() & 0o777, 0o755);
            assert_eq!(fs::read_link(dir.join("out/a/link")).unwrap(), Path::new("run"));
        }
        assert!(!dir.join("evil").exists());
        assert!(calls.get() > 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
