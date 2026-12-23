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
    /// The profile folder (Chromium: holds Bookmarks, History and Login Data; Firefox: places.sqlite).
    profile: PathBuf,
    /// The Chromium "User Data" folder, which holds Local State (the wrapped password key).
    data: PathBuf,
    /// Where the browser's program may be, for its icon.
    apps: Vec<PathBuf>,
    last_used: SystemTime,
}

pub struct Imported {
    pub bookmarks: Vec<Visit>,
    pub history: Vec<Visit>,
    /// Saved logins, decrypted locally: (origin, username, password).
    pub logins: Vec<(String, String, String)>,
    /// Passwords that couldn't be decrypted here (e.g. Chrome's app-bound encryption on Windows).
    pub locked: usize,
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
            Some(Source { id, name, kind, profile, data, apps, last_used })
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
            let (logins, locked) = chromium_logins(&source);
            Ok(Imported { bookmarks, history, logins, locked })
        }
        // Firefox keeps passwords in logins.json, encrypted with an NSS key that may have a primary
        // password: out of scope here, so bookmarks and history only.
        Kind::Firefox => with_copy(&source.profile.join("places.sqlite"), source.name, |db| {
            Ok(Imported {
                bookmarks: query(db, FIREFOX_BOOKMARKS, micros_to_ms)?,
                history: query(db, FIREFOX_HISTORY, micros_to_ms)?,
                logins: vec![],
                locked: 0,
            })
        }),
    }
}

const CHROMIUM_LOGINS: &str = "SELECT origin_url, username_value, password_value FROM logins \
     WHERE blacklisted_by_user = 0 AND origin_url LIKE 'http%'";

/// Reads and decrypts the saved logins from a Chromium browser's "Login Data". Returns the logins
/// it could decrypt and how many it couldn't (Chrome's newer app-bound encryption on Windows locks
/// passwords to the browser, so those can't be moved). All decryption happens locally.
fn chromium_logins(source: &Source) -> (Vec<(String, String, String)>, usize) {
    let db = source.profile.join("Login Data");
    if !db.is_file() {
        return (vec![], 0);
    }
    let key = crypt::key(&source.data.join("Local State"), source.id);
    let rows = with_copy(&db, source.name, |db| {
        let mut stmt = db.prepare(CHROMIUM_LOGINS).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?)))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect::<Vec<_>>();
        Ok::<_, String>(rows)
    });
    let Ok(rows) = rows else { return (vec![], 0) };
    let (mut out, mut locked) = (Vec::new(), 0);
    for (url, user, blob) in rows {
        let Some(origin) = crate::passwords::origin_of(&url) else { continue };
        if blob.is_empty() {
            continue;
        }
        match crypt::decrypt(&blob, key.as_deref()) {
            Some(password) if !password.is_empty() => out.push((origin, user, password)),
            Some(_) => {} // decrypted to an empty password: nothing to save
            None => locked += 1,
        }
    }
    (out, locked)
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
    // In Onyx's own folder, not the shared temp folder, where another user could plant links.
    let dir = crate::app::profile_dir().with_file_name(format!("import-{}", std::process::id()));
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
/// (macOS only: on Windows the page draws a letter tile, as pulling icons out of programs took a
/// hidden PowerShell script, which antivirus programs rightly treat as suspicious).
pub fn icons(sources: &[Source]) -> Vec<Option<String>> {
    let apps: Vec<Option<&PathBuf>> = sources.iter().map(|s| s.apps.iter().find(|p| p.exists())).collect();
    platform_icons(&apps)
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

#[cfg(not(target_os = "macos"))]
fn platform_icons(apps: &[Option<&PathBuf>]) -> Vec<Option<String>> {
    apps.iter().map(|_| None).collect() // the page draws a letter tile
}

/// Decrypting a Chromium browser's saved passwords, locally. Chromium encrypts each with a
/// per-profile AES key: AES-256-GCM on Windows (the key is DPAPI-wrapped in Local State), and
/// AES-128-CBC on macOS/Linux (the key is PBKDF2-SHA1 of a Keychain/keyring secret).
mod crypt {
    use std::path::Path;

    /// The AES key for this browser's saved passwords, or None if it can't be obtained here.
    #[cfg(target_os = "windows")]
    pub fn key(local_state: &Path, _id: &str) -> Option<Vec<u8>> {
        use base64::{Engine as _, prelude::BASE64_STANDARD};
        let state: serde_json::Value = serde_json::from_slice(&std::fs::read(local_state).ok()?).ok()?;
        let wrapped = BASE64_STANDARD.decode(state["os_crypt"]["encrypted_key"].as_str()?).ok()?;
        dpapi_unwrap(wrapped.strip_prefix(b"DPAPI")?)
    }

    #[cfg(target_os = "macos")]
    pub fn key(_local_state: &Path, id: &str) -> Option<Vec<u8>> {
        // The browser's passphrase lives in the login Keychain under "<Name> Safe Storage".
        let name = match id {
            "chrome" => "Chrome",
            "edge" => "Microsoft Edge",
            "brave" => "Brave",
            "opera" => "Opera",
            "operagx" => "Opera GX",
            "vivaldi" => "Vivaldi",
            "chromium" => "Chromium",
            _ => return None,
        };
        let pass = security_framework::passwords::get_generic_password(&format!("{name} Safe Storage"), name).ok()?;
        Some(pbkdf2_key(&pass, 1003))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    pub fn key(_local_state: &Path, _id: &str) -> Option<Vec<u8>> {
        // Onyx ships only for Windows and macOS. On Linux (development) decrypt only the default
        // "peanuts" key; passwords kept in a real keyring (v11) are left locked.
        Some(pbkdf2_key(b"peanuts", 1))
    }

    #[cfg(not(target_os = "windows"))]
    fn pbkdf2_key(passphrase: &[u8], iterations: u32) -> Vec<u8> {
        let mut key = [0u8; 16];
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(passphrase, b"saltysalt", iterations, &mut key);
        key.to_vec()
    }

    /// Decrypts one stored password blob. `key` is the per-profile AES key from `key()`.
    pub fn decrypt(blob: &[u8], key: Option<&[u8]>) -> Option<String> {
        match blob.get(..3) {
            Some(b"v20") => None, // Windows app-bound encryption: tied to the browser, unreadable here
            Some(b"v10") | Some(b"v11") => platform_decrypt(key?, &blob[3..]),
            _ => legacy_decrypt(blob), // no version prefix: a legacy DPAPI blob (older Windows Chrome)
        }
    }

    #[cfg(target_os = "windows")]
    fn platform_decrypt(key: &[u8], rest: &[u8]) -> Option<String> {
        // 12-byte nonce + ciphertext + 16-byte GCM tag, AES-256-GCM.
        use aes_gcm::{Aes256Gcm, Nonce, aead::Aead, aead::KeyInit};
        if rest.len() < 12 + 16 {
            return None;
        }
        let cipher = Aes256Gcm::new_from_slice(key).ok()?;
        let (nonce, ciphertext) = rest.split_at(12);
        String::from_utf8(cipher.decrypt(Nonce::from_slice(nonce), ciphertext).ok()?).ok()
    }

    #[cfg(not(target_os = "windows"))]
    fn platform_decrypt(key: &[u8], ciphertext: &[u8]) -> Option<String> {
        // AES-128-CBC, IV = 16 spaces, PKCS7 padding.
        use cbc::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
        let mut buf = ciphertext.to_vec();
        let plain = cbc::Decryptor::<aes::Aes128>::new_from_slices(key, &[0x20; 16])
            .ok()?
            .decrypt_padded_mut::<Pkcs7>(&mut buf)
            .ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }

    #[cfg(target_os = "windows")]
    fn legacy_decrypt(blob: &[u8]) -> Option<String> {
        String::from_utf8(dpapi_unwrap(blob)?).ok()
    }

    #[cfg(not(target_os = "windows"))]
    fn legacy_decrypt(_blob: &[u8]) -> Option<String> {
        None
    }

    #[cfg(target_os = "windows")]
    fn dpapi_unwrap(data: &[u8]) -> Option<Vec<u8>> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: input points at `data` for the call; Windows allocates output, freed below.
        let ok = unsafe {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        };
        if ok == 0 {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
        unsafe { LocalFree(output.pbData.cast()) };
        Some(bytes)
    }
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
    fn version_prefixes() {
        // App-bound and empty blobs never decrypt; the key is required for v10/v11.
        assert_eq!(crypt::decrypt(b"v20abc", Some(&[0u8; 16])), None);
        assert_eq!(crypt::decrypt(b"v10short", None), None);
    }

    // Decryption past the OS key store can only be exercised off Windows (the Linux "peanuts" key
    // stands in for the Keychain/keyring). The Windows AES-256-GCM path is the same shape.
    #[cfg(not(target_os = "windows"))]
    #[test]
    fn reads_and_decrypts_chromium_logins() {
        use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
        let mut aes_key = [0u8; 16];
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(b"peanuts", b"saltysalt", 1, &mut aes_key);
        let encrypt = |password: &str| {
            let mut buf = vec![0u8; password.len() + 16];
            buf[..password.len()].copy_from_slice(password.as_bytes());
            let ct = cbc::Encryptor::<aes::Aes128>::new_from_slices(&aes_key, &[0x20; 16])
                .unwrap()
                .encrypt_padded_mut::<Pkcs7>(&mut buf, password.len())
                .unwrap();
            [b"v10", ct].concat()
        };

        let dir = std::env::temp_dir().join(format!("onyx-login-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        {
            let db = Connection::open(dir.join("Login Data")).unwrap();
            db.execute_batch(
                "CREATE TABLE logins(origin_url TEXT, username_value TEXT, password_value BLOB, blacklisted_by_user INTEGER DEFAULT 0);",
            )
            .unwrap();
            let add = |url: &str, user: &str, blob: Vec<u8>, blocked: i64| {
                db.execute("INSERT INTO logins VALUES (?1, ?2, ?3, ?4)", rusqlite::params![url, user, blob, blocked]).unwrap();
            };
            add("https://example.com/login", "ann", encrypt("p@ss, w\"rd"), 0);
            add("https://site.test/", "bob", encrypt(""), 0); // empty password: skipped
            add("https://blocked.test/", "x", encrypt("y"), 1); // "never save" site: skipped
            add("android://abc@com.app/", "z", encrypt("w"), 0); // non-web: skipped
        }
        let source = Source {
            id: "chrome", name: "Chrome", kind: Kind::Chromium,
            profile: dir.clone(), data: dir.clone(), apps: vec![], last_used: SystemTime::now(),
        };
        let (logins, locked) = chromium_logins(&source);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(locked, 0);
        assert_eq!(logins, vec![("https://example.com".to_string(), "ann".to_string(), "p@ss, w\"rd".to_string())]);
    }
}
