//! Saved passwords. The list of sites and usernames is passwords.json next to the profile; each
//! password is encrypted by the operating system, so copying the file to another computer or
//! user account doesn't reveal it: DPAPI on Windows, the login Keychain on macOS. Linux builds
//! (development only) keep passwords in memory until Onyx quits.
//! Runs on the UI thread.

use crate::store;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

const FILE: &str = "passwords.json";

#[derive(Serialize, Deserialize, Clone)]
pub struct Login {
    pub id: u64,
    /// "https://example.com" (scheme, host and port): a login is only offered on its own site.
    pub origin: String,
    pub username: String,
    /// The encrypted password (Windows); empty where the system keeps it (macOS Keychain).
    #[serde(default)]
    secret: String,
    pub created: u64,
    #[serde(default)]
    pub used: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct Vault {
    logins: Vec<Login>,
    /// Sites where the user chose "Never save".
    never: Vec<String>,
    next_id: u64,
}

thread_local! {
    static VAULT: RefCell<Option<Vault>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Vault) -> R) -> R {
    VAULT.with(|v| f(v.borrow_mut().get_or_insert_with(|| store::load(FILE).unwrap_or_default())))
}

fn save(vault: &Vault) {
    store::save(FILE, vault);
}

/// "https://accounts.example.com:8443/login?x" -> "https://accounts.example.com:8443". Web pages only.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h); // never user:pass@
    (!host.is_empty()).then(|| format!("{scheme}://{}", host.to_ascii_lowercase()))
}

pub fn logins_for(origin: &str) -> Vec<Login> {
    with(|v| v.logins.iter().filter(|l| l.origin == origin).cloned().collect())
}

pub fn all() -> Vec<Login> {
    with(|v| {
        let mut list = v.logins.clone();
        list.sort_by(|a, b| a.origin.cmp(&b.origin).then(a.username.cmp(&b.username)));
        list
    })
}

pub enum Saved {
    New,
    /// This username is saved here with another password.
    Changed,
    Same,
}

/// What saving would do, without saving: for the "Save password?" / "Update password?" question.
pub fn check(origin: &str, username: &str, password: &str) -> Saved {
    match with(|v| v.logins.iter().find(|l| l.origin == origin && l.username == username).map(|l| l.id)) {
        None => Saved::New,
        Some(id) if self::password(id).as_deref() == Some(password) => Saved::Same,
        Some(_) => Saved::Changed,
    }
}

/// Saves a login, or the new password of a saved one.
pub fn remember(origin: &str, username: &str, password: &str) -> Result<(), String> {
    let existing = with(|v| v.logins.iter().find(|l| l.origin == origin && l.username == username).map(|l| l.id));
    let id = existing.unwrap_or_else(|| with(|v| {
        v.next_id += 1;
        v.next_id
    }));
    let secret = system::protect(id, password)?;
    with(|v| {
        match v.logins.iter_mut().find(|l| l.id == id) {
            Some(login) => login.secret = secret,
            None => v.logins.push(Login { id, origin: origin.into(), username: username.into(), secret, created: store::now(), used: 0 }),
        }
        v.never.retain(|o| o != origin);
        save(v);
    });
    Ok(())
}

pub fn password(id: u64) -> Option<String> {
    let secret = with(|v| v.logins.iter().find(|l| l.id == id).map(|l| l.secret.clone()))?;
    system::unprotect(id, &secret)
}

pub fn mark_used(id: u64) {
    with(|v| {
        if let Some(login) = v.logins.iter_mut().find(|l| l.id == id) {
            login.used = store::now();
            save(v);
        }
    });
}

pub fn delete(id: u64) {
    system::forget(id);
    with(|v| {
        v.logins.retain(|l| l.id != id);
        save(v);
    });
}

pub fn never(origin: &str) -> bool {
    with(|v| v.never.iter().any(|o| o == origin))
}

pub fn set_never(origin: &str, on: bool) {
    with(|v| {
        v.never.retain(|o| o != origin);
        if on {
            v.never.push(origin.to_string());
        }
        save(v);
    });
}

pub fn never_list() -> Vec<String> {
    with(|v| v.never.clone())
}

/// The keyring name of a secret. Each instance numbers its logins from 1 again, so an instance's
/// logins carry its number; proxy passwords (ids with the top bit set) are shared by all of them.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn keyring_key(id: u64) -> String {
    match crate::app::instance() {
        Some((n, _)) if id >> 63 == 0 => format!("{n}:{id}"),
        _ => id.to_string(),
    }
}

/// Other secrets Onyx keeps the same way (proxy passwords). `id` must not be a login's id.
pub fn protect_secret(id: u64, secret: &str) -> Result<String, String> {
    system::protect(id, secret)
}

pub fn unprotect_secret(id: u64, protected: &str) -> Option<String> {
    system::unprotect(id, protected)
}

pub fn forget_secret(id: u64) {
    system::forget(id);
}

#[cfg(target_os = "windows")]
mod system {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

    /// Only this Windows user, on this computer, can decrypt the result.
    pub fn protect(_id: u64, password: &str) -> Result<String, String> {
        let input = CRYPT_INTEGER_BLOB { cbData: password.len() as u32, pbData: password.as_ptr() as *mut u8 };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: input points at `password` for the call; Windows allocates output, freed below.
        let ok = unsafe { CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output) };
        if ok == 0 {
            return Err("Windows could not encrypt the password".into());
        }
        // SAFETY: Windows filled output with cbData bytes.
        let bytes = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
        unsafe { LocalFree(output.pbData.cast()) };
        Ok(BASE64_STANDARD.encode(bytes))
    }

    pub fn unprotect(_id: u64, secret: &str) -> Option<String> {
        let mut bytes = BASE64_STANDARD.decode(secret).ok()?;
        let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_mut_ptr() };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as in protect.
        let ok = unsafe { CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output) };
        if ok == 0 {
            return None;
        }
        let plain = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
        unsafe { LocalFree(output.pbData.cast()) };
        String::from_utf8(plain).ok()
    }

    pub fn forget(_id: u64) {}
}

#[cfg(target_os = "macos")]
mod system {
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    const SERVICE: &str = "Onyx saved password";

    /// The password goes into the login Keychain; the file keeps nothing.
    pub fn protect(id: u64, password: &str) -> Result<String, String> {
        set_generic_password(SERVICE, &super::keyring_key(id), password.as_bytes()).map_err(|e| format!("Keychain: {e}"))?;
        Ok(String::new())
    }

    pub fn unprotect(id: u64, _secret: &str) -> Option<String> {
        String::from_utf8(get_generic_password(SERVICE, &super::keyring_key(id)).ok()?).ok()
    }

    pub fn forget(id: u64) {
        let _ = delete_generic_password(SERVICE, &super::keyring_key(id));
    }
}

#[cfg(all(target_os = "linux", not(test)))]
mod system {
    use secret_service::{EncryptionType, blocking::SecretService};
    use std::collections::HashMap;

    const SERVICE: &str = "Onyx saved password";

    fn attributes(id: &str) -> HashMap<&str, &str> {
        HashMap::from([("service", SERVICE), ("id", id)])
    }

    fn keyring() -> Result<SecretService<'static>, String> {
        SecretService::connect(EncryptionType::Dh)
            .map_err(|e| format!("No keyring is running (install gnome-keyring or KeePassXC with Secret Service): {e}"))
    }

    /// The password goes into the desktop keyring (GNOME Keyring, KWallet, KeePassXC); the file keeps nothing.
    pub fn protect(id: u64, password: &str) -> Result<String, String> {
        let ss = keyring()?;
        let collection = ss.get_default_collection().map_err(|e| format!("Keyring: {e}"))?;
        if collection.is_locked().unwrap_or(false) {
            collection.unlock().map_err(|e| format!("Keyring is locked: {e}"))?;
        }
        let id = super::keyring_key(id);
        collection
            .create_item(&format!("Onyx password {id}"), attributes(&id), password.as_bytes(), true, "text/plain")
            .map_err(|e| format!("Keyring: {e}"))?;
        Ok(String::new())
    }

    pub fn unprotect(id: u64, _secret: &str) -> Option<String> {
        let ss = keyring().ok()?;
        let id = super::keyring_key(id);
        let found = ss.search_items(attributes(&id)).ok()?;
        let item = match found.unlocked.into_iter().next() {
            Some(item) => item,
            None => {
                let item = found.locked.into_iter().next()?;
                item.unlock().ok()?;
                item
            }
        };
        String::from_utf8(item.get_secret().ok()?).ok()
    }

    pub fn forget(id: u64) {
        let Ok(ss) = keyring() else { return };
        let id = super::keyring_key(id);
        if let Ok(found) = ss.search_items(attributes(&id)) {
            for item in found.unlocked.iter().chain(&found.locked) {
                let _ = item.delete();
            }
        }
    }
}

// Tests (and other Unixes) keep passwords in memory: a test run has no desktop keyring.
#[cfg(any(test, not(any(target_os = "windows", target_os = "macos", target_os = "linux"))))]
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod system {
    use std::{collections::HashMap, sync::Mutex};

    static MEMORY: Mutex<Option<HashMap<u64, String>>> = Mutex::new(None);

    pub fn protect(id: u64, password: &str) -> Result<String, String> {
        MEMORY.lock().map_err(|e| e.to_string())?.get_or_insert_with(HashMap::new).insert(id, password.to_string());
        Ok(String::new())
    }

    pub fn unprotect(id: u64, _secret: &str) -> Option<String> {
        MEMORY.lock().ok()?.as_ref()?.get(&id).cloned()
    }

    pub fn forget(id: u64) {
        if let Ok(mut memory) = MEMORY.lock() {
            memory.get_or_insert_with(HashMap::new).remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        assert_eq!(origin_of("https://Accounts.Example.com/login?x=1").as_deref(), Some("https://accounts.example.com"));
        assert_eq!(origin_of("http://localhost:8080/").as_deref(), Some("http://localhost:8080"));
        assert_eq!(origin_of("https://user:pw@evil.com/").as_deref(), Some("https://evil.com"));
        assert_eq!(origin_of("file:///C:/x.html"), None);
        assert_eq!(origin_of("javascript:alert(1)"), None);
    }

    #[test]
    fn save_update_and_delete() {
        let dir = std::env::temp_dir().join(format!("onyx-pw-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("profile")).unwrap();
        crate::app::set_profile_dir_for_tests(dir.join("profile"));
        let site = "https://example.com";
        assert!(matches!(check(site, "ann", "one"), Saved::New));
        remember(site, "ann", "one").unwrap();
        assert!(matches!(check(site, "ann", "one"), Saved::Same));
        assert!(matches!(check(site, "ann", "two"), Saved::Changed));
        remember(site, "ann", "two").unwrap();
        let logins = logins_for(site);
        assert_eq!(logins.len(), 1);
        assert_eq!(password(logins[0].id).as_deref(), Some("two"));
        assert!(logins_for("https://evil.com").is_empty());
        store::flush();
        let file = std::fs::read_to_string(dir.join(FILE)).unwrap();
        assert!(!file.contains("two"), "passwords are never written in plain text");
        set_never("https://other.com", true);
        assert!(never("https://other.com"));
        delete(logins[0].id);
        assert!(logins_for(site).is_empty() && password(logins[0].id).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
