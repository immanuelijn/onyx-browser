//! Moving in from another browser: finds the browsers on this computer (Chrome, Edge, Brave,
//! Opera, Vivaldi, Firefox...) and copies their bookmarks and history into Onyx. Their files are
//! only read: a copy of each database is opened, never the original.
//! Runs on a background thread; nothing here touches CEF.

use crate::store::Visit;
use rusqlite::Connection;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How many history visits Onyx takes (it keeps 3,000 in all).
const HISTORY_LIMIT: usize = 3000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Chromium,
    Firefox,
}

pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    kind: Kind,
    /// The profile folder (Chromium: holds Bookmarks and History; Firefox: holds places.sqlite).
    profile: PathBuf,
    /// Where the browser's program may be, for its icon.
    apps: Vec<PathBuf>,
    last_used: SystemTime,
}

pub struct Imported {
    pub bookmarks: Vec<Visit>,
    pub history: Vec<Visit>,
}

/// Where each browser keeps its data, as (id, name, kind, data folder, program locations).
/// A Chromium "data folder" is its "User Data" folder, except Opera's, which is the profile itself.
fn candidates() -> Vec<(&'static str, &'static str, Kind, PathBuf, Vec<PathBuf>)> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    #[cfg(target_os = "windows")]
    {
        let (Some(local), Some(roaming)) = (env("LOCALAPPDATA"), env("APPDATA")) else { return vec![] };
        let programs: Vec<PathBuf> = [env("ProgramFiles"), env("ProgramFiles(x86)"), Some(local.clone())].into_iter().flatten().collect();
        let apps = |rel: &str| programs.iter().map(|p| p.join(rel)).collect::<Vec<_>>();
        vec![
            ("chrome", "Chrome", Kind::Chromium, local.join(r"Google\Chrome\User Data"), apps(r"Google\Chrome\Application\chrome.exe")),
            ("edge", "Edge", Kind::Chromium, local.join(r"Microsoft\Edge\User Data"), apps(r"Microsoft\Edge\Application\msedge.exe")),
            ("brave", "Brave", Kind::Chromium, local.join(r"BraveSoftware\Brave-Browser\User Data"), apps(r"BraveSoftware\Brave-Browser\Application\brave.exe")),
            ("opera", "Opera", Kind::Chromium, roaming.join(r"Opera Software\Opera Stable"), vec![local.join(r"Programs\Opera\opera.exe"), local.join(r"Programs\Opera\launcher.exe")]),
            ("operagx", "Opera GX", Kind::Chromium, roaming.join(r"Opera Software\Opera GX Stable"), vec![local.join(r"Programs\Opera GX\opera.exe"), local.join(r"Programs\Opera GX\launcher.exe")]),
            ("vivaldi", "Vivaldi", Kind::Chromium, local.join(r"Vivaldi\User Data"), apps(r"Vivaldi\Application\vivaldi.exe")),
            ("chromium", "Chromium", Kind::Chromium, local.join(r"Chromium\User Data"), apps(r"Chromium\Application\chrome.exe")),
            ("firefox", "Firefox", Kind::Firefox, roaming.join(r"Mozilla\Firefox\Profiles"), apps(r"Mozilla Firefox\firefox.exe")),
        ]
    }
    #[cfg(target_os = "macos")]
    {
        let Some(home) = env("HOME") else { return vec![] };
        let support = home.join("Library/Application Support");
        let app = |name: &str| vec![PathBuf::from("/Applications").join(name), home.join("Applications").join(name)];
        vec![
            ("chrome", "Chrome", Kind::Chromium, support.join("Google/Chrome"), app("Google Chrome.app")),
            ("edge", "Edge", Kind::Chromium, support.join("Microsoft Edge"), app("Microsoft Edge.app")),
            ("brave", "Brave", Kind::Chromium, support.join("BraveSoftware/Brave-Browser"), app("Brave Browser.app")),
            ("opera", "Opera", Kind::Chromium, support.join("com.operasoftware.Opera"), app("Opera.app")),
            ("operagx", "Opera GX", Kind::Chromium, support.join("com.operasoftware.OperaGX"), app("Opera GX.app")),
            ("vivaldi", "Vivaldi", Kind::Chromium, support.join("Vivaldi"), app("Vivaldi.app")),
            ("chromium", "Chromium", Kind::Chromium, support.join("Chromium"), app("Chromium.app")),
            ("firefox", "Firefox", Kind::Firefox, support.join("Firefox/Profiles"), app("Firefox.app")),
        ]
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let Some(home) = env("HOME") else { return vec![] };
        let config = home.join(".config");
        vec![
            ("chrome", "Chrome", Kind::Chromium, config.join("google-chrome"), vec![]),
            ("edge", "Edge", Kind::Chromium, config.join("microsoft-edge"), vec![]),
            ("brave", "Brave", Kind::Chromium, config.join("BraveSoftware/Brave-Browser"), vec![]),
            ("opera", "Opera", Kind::Chromium, config.join("opera"), vec![]),
            ("vivaldi", "Vivaldi", Kind::Chromium, config.join("vivaldi"), vec![]),
            ("chromium", "Chromium", Kind::Chromium, config.join("chromium"), vec![]),
            ("firefox", "Firefox", Kind::Firefox, home.join(".mozilla/firefox"), vec![]),
        ]
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The profile the user last used in a Chromium "User Data" folder (Opera's folder is the profile).
fn chromium_profile(data: &Path) -> Option<PathBuf> {
    let has_data = |p: &Path| p.join("Bookmarks").is_file() || p.join("History").is_file();
    if has_data(data) {
        return Some(data.to_path_buf());
    }
    let last_used = std::fs::read(data.join("Local State"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|state| state["profile"]["last_used"].as_str().map(String::from));
    last_used.into_iter().chain(["Default".to_string()]).map(|name| data.join(name)).find(|p| has_data(p))
}

/// Firefox: the profile whose places.sqlite changed last.
fn firefox_profile(profiles: &Path) -> Option<PathBuf> {
    std::fs::read_dir(profiles)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| Some((modified(&p.join("places.sqlite"))?, p)))
        .max_by_key(|(time, _)| *time)
        .map(|(_, p)| p)
}

/// The browsers found on this computer, the one used most recently first.
pub fn detect() -> Vec<Source> {
    let mut found: Vec<Source> = candidates()
        .into_iter()
        .filter_map(|(id, name, kind, data, apps)| {
            let profile = match kind {
                Kind::Chromium => chromium_profile(&data)?,
                Kind::Firefox => firefox_profile(&data)?,
            };
            let files: &[&str] = if kind == Kind::Firefox { &["places.sqlite"] } else { &["History", "Bookmarks"] };
            let last_used = files.iter().filter_map(|f| modified(&profile.join(f))).max()?;
            Some(Source { id, name, kind, profile, apps, last_used })
        })
        .collect();
    found.sort_by(|a, b| b.last_used.cmp(&a.last_used));
    found
}

/// Copies the bookmarks and history of browser `id`.
pub fn import(id: &str) -> Result<Imported, String> {
    let source = detect().into_iter().find(|s| s.id == id).ok_or("That browser's data wasn't found.")?;
    match source.kind {
        Kind::Chromium => {
            let bookmarks = match std::fs::read(source.profile.join("Bookmarks")) {
                Ok(bytes) => chromium_bookmarks(&serde_json::from_slice(&bytes).map_err(|e| format!("Couldn't read the bookmarks: {e}"))?),
                Err(_) => vec![], // no bookmarks yet
            };
            let history = if source.profile.join("History").is_file() {
                with_copy(&source.profile.join("History"), source.name, |db| query(db, CHROMIUM_HISTORY, webkit_to_ms))?
            } else {
                vec![]
            };
            Ok(Imported { bookmarks, history })
        }
        Kind::Firefox => with_copy(&source.profile.join("places.sqlite"), source.name, |db| {
            Ok(Imported { bookmarks: query(db, FIREFOX_BOOKMARKS, micros_to_ms)?, history: query(db, FIREFOX_HISTORY, micros_to_ms)? })
        }),
    }
}

const CHROMIUM_HISTORY: &str = "SELECT u.url, u.title, v.visit_time FROM visits v JOIN urls u ON u.id = v.url \
     WHERE u.url LIKE 'http%' ORDER BY v.visit_time DESC LIMIT ?1";
const FIREFOX_HISTORY: &str = "SELECT p.url, IFNULL(p.title, ''), v.visit_date FROM moz_historyvisits v JOIN moz_places p ON p.id = v.place_id \
     WHERE p.url LIKE 'http%' ORDER BY v.visit_date DESC LIMIT ?1";
const FIREFOX_BOOKMARKS: &str = "SELECT p.url, IFNULL(b.title, ''), b.dateAdded FROM moz_bookmarks b JOIN moz_places p ON p.id = b.fk \
     WHERE b.type = 1 AND p.url LIKE 'http%' ORDER BY b.position LIMIT ?1";

/// Chromium's times: microseconds since 1601. Onyx's: milliseconds since 1970.
fn webkit_to_ms(t: i64) -> u64 {
    (t / 1000 - 11_644_473_600_000).max(0) as u64
}

fn micros_to_ms(t: i64) -> u64 {
    (t / 1000).max(0) as u64
}

/// Rows of (url, title, time), oldest first like Onyx's own history.
fn query(db: &Connection, sql: &str, time: fn(i64) -> u64) -> Result<Vec<Visit>, String> {
    let read = || -> rusqlite::Result<Vec<Visit>> {
        let mut statement = db.prepare(sql)?;
        let rows = statement.query_map([HISTORY_LIMIT as i64], |r| {
            Ok(Visit { url: r.get(0)?, title: r.get::<_, Option<String>>(1)?.unwrap_or_default(), time: time(r.get(2)?) })
        })?;
        rows.collect()
    };
    let mut rows = read().map_err(|e| format!("Couldn't read the browser's data: {e}"))?;
    rows.sort_by_key(|v| v.time);
    Ok(rows)
}

/// Opens a copy of an SQLite file (with its write-ahead log), so the browser can stay open.
fn with_copy<T>(file: &Path, name: &str, read: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
    let dir = std::env::temp_dir().join(format!("onyx-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let copy = dir.join("data.sqlite");
    let result = (|| {
        std::fs::copy(file, &copy).map_err(|_| format!("{name} is using its files. Close {name} and try again."))?;
        let wal = PathBuf::from(format!("{}-wal", file.display()));
        if wal.is_file() {
            let _ = std::fs::copy(&wal, dir.join("data.sqlite-wal"));
        }
        let db = Connection::open(&copy).map_err(|e| format!("Couldn't open {name}'s data: {e}"))?;
        read(&db)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// Every web bookmark in a Chromium Bookmarks file, bookmarks bar first. Onyx has no folders,
/// so folders are flattened.
fn chromium_bookmarks(file: &Value) -> Vec<Visit> {
    fn walk(node: &Value, out: &mut Vec<Visit>) {
        if node["type"] == "url" {
            let url = node["url"].as_str().unwrap_or_default();
            if url.starts_with("http") && !out.iter().any(|v| v.url == url) {
                let added = node["date_added"].as_str().and_then(|t| t.parse().ok()).unwrap_or(0);
                out.push(Visit { url: url.into(), title: node["name"].as_str().unwrap_or_default().into(), time: webkit_to_ms(added) });
            }
        }
        for child in node["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    for root in ["bookmark_bar", "other", "synced"] {
        walk(&file["roots"][root], &mut out);
    }
    out
}

/// The browsers' own app icons as PNG data: URLs, taken from their programs on this computer
/// (on Windows one PowerShell run for all of them).
pub fn icons(sources: &[Source]) -> Vec<Option<String>> {
    let apps: Vec<Option<&PathBuf>> = sources.iter().map(|s| s.apps.iter().find(|p| p.exists())).collect();
    platform_icons(&apps)
}

#[cfg(target_os = "windows")]
fn platform_icons(apps: &[Option<&PathBuf>]) -> Vec<Option<String>> {
    use std::os::windows::process::CommandExt;
    // WPF keeps the icon's transparency (System.Drawing's ToBitmap loses it).
    let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
    let list = apps.iter().map(|p| p.map(|p| quote(p)).unwrap_or("''".into())).collect::<Vec<_>>().join(",");
    let script = format!(
        r#"Add-Type -AssemblyName PresentationCore,WindowsBase
Add-Type -Namespace OnyxIcons -Name N -MemberDefinition '[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern uint PrivateExtractIcons(string f,int i,int cx,int cy,IntPtr[] h,int[] id,uint n,uint fl); [DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr h);'
foreach ($p in @({list})) {{
  $out = '-'
  try {{
    $h = New-Object IntPtr[] 1; $id = New-Object int[] 1
    if ($p -and [OnyxIcons.N]::PrivateExtractIcons($p, 0, 128, 128, $h, $id, 1, 0) -gt 0 -and $h[0] -ne [IntPtr]::Zero) {{
      $img = [System.Windows.Interop.Imaging]::CreateBitmapSourceFromHIcon($h[0], [System.Windows.Int32Rect]::Empty, [System.Windows.Media.Imaging.BitmapSizeOptions]::FromEmptyOptions())
      $enc = New-Object System.Windows.Media.Imaging.PngBitmapEncoder
      $enc.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($img))
      $m = New-Object IO.MemoryStream; $enc.Save($m); $out = [Convert]::ToBase64String($m.ToArray())
      [void][OnyxIcons.N]::DestroyIcon($h[0])
    }}
  }} catch {{}}
  $out
}}"#
    );
    let encoded = utf16_base64(&script);
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &encoded])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output();
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    apps.iter().map(|_| lines.next().filter(|l| *l != "-").map(|b64| format!("data:image/png;base64,{b64}"))).collect()
}

#[cfg(target_os = "macos")]
fn platform_icons(apps: &[Option<&PathBuf>]) -> Vec<Option<String>> {
    apps.iter()
        .map(|app| {
            let app = (*app)?;
            let plist = app.join("Contents/Info");
            let out = std::process::Command::new("defaults").arg("read").arg(&plist).arg("CFBundleIconFile").output().ok()?;
            let mut name = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !name.ends_with(".icns") {
                name.push_str(".icns");
            }
            let png = std::env::temp_dir().join(format!("onyx-icon-{}.png", std::process::id()));
            let ok = std::process::Command::new("sips")
                .args(["-s", "format", "png", "-Z", "128"])
                .arg(app.join("Contents/Resources").join(&name))
                .arg("--out")
                .arg(&png)
                .output()
                .is_ok_and(|o| o.status.success());
            let bytes = ok.then(|| std::fs::read(&png).ok()).flatten();
            let _ = std::fs::remove_file(&png);
            Some(format!("data:image/png;base64,{}", crate::store::base64(&bytes?)))
        })
        .collect()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_icons(apps: &[Option<&PathBuf>]) -> Vec<Option<String>> {
    apps.iter().map(|_| None).collect() // the page draws a letter tile
}

/// PowerShell's -EncodedCommand: base64 of UTF-16LE.
#[cfg(any(target_os = "windows", test))]
fn utf16_base64(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    crate::store::base64(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_chromium_bookmarks_and_times() {
        let file = serde_json::json!({ "roots": {
            "bookmark_bar": { "type": "folder", "children": [
                { "type": "url", "name": "Wiki", "url": "https://wikipedia.org/", "date_added": "13300000000000000" },
                { "type": "folder", "name": "Work", "children": [
                    { "type": "url", "name": "Mail", "url": "https://proton.me/", "date_added": "0" },
                    { "type": "url", "name": "Script", "url": "javascript:alert(1)" } ] } ] },
            "other": { "type": "folder", "children": [ { "type": "url", "name": "Again", "url": "https://wikipedia.org/" } ] } } });
        let marks = chromium_bookmarks(&file);
        assert_eq!(marks.iter().map(|m| m.title.as_str()).collect::<Vec<_>>(), ["Wiki", "Mail"]);
        assert_eq!(marks[0].time, 1_655_526_400_000); // 13300000000000000 µs since 1601 = 2022-06-18
    }

    #[test]
    fn reads_history_from_a_copy() {
        let dir = std::env::temp_dir().join(format!("onyx-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("History");
        {
            let db = Connection::open(&file).unwrap();
            db.execute_batch(
                "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT);
                 CREATE TABLE visits(id INTEGER PRIMARY KEY, url INTEGER, visit_time INTEGER);
                 INSERT INTO urls VALUES (1, 'https://a.com/', 'A'), (2, 'file:///c:/x', 'X');
                 INSERT INTO visits VALUES (1, 1, 13300000000000000), (2, 2, 13300000000000001), (3, 1, 13300000001000000);",
            )
            .unwrap();
        }
        let visits = with_copy(&file, "Test", |db| query(db, CHROMIUM_HISTORY, webkit_to_ms)).unwrap();
        assert_eq!(visits.len(), 2);
        assert!(visits[0].time < visits[1].time && visits[0].url == "https://a.com/");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn encodes_powershell_commands() {
        assert_eq!(utf16_base64("ab"), "YQBiAA==");
    }
}
