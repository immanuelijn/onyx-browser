//! What setup actually does: close a running Onyx, unpack the new version, add shortcuts.
//! Windows: %LOCALAPPDATA%\Programs\Onyx (no admin rights). macOS: /Applications/Onyx.app,
//! or ~/Applications when /Applications isn't writable. The profile (logins, settings) is
//! kept elsewhere and never touched.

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
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData/Local"));
        local.join("Programs").join("Onyx")
    }
}

fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default()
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
    if cfg!(windows) {
        powershell(&format!("{}; if (& $running) {{ exit 1 }}", running_script())).is_err()
    } else {
        Command::new("pgrep").args(["-f", "Onyx.app/Contents/MacOS/Onyx"]).output().is_ok_and(|o| o.status.success())
    }
}

/// Closes Onyx. Unsaved form text in open tabs is lost, which the screen says before asking.
pub fn close_onyx() -> Result<(), String> {
    if cfg!(windows) {
        powershell(&format!(
            "{}; & $running | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 2; if (& $running) {{ exit 1 }}",
            running_script()
        ))
        .map_err(|_| "Onyx could not be closed. Restart your computer, then run setup again.".to_string())
    } else {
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

fn running_script() -> String {
    format!(
        "$dest = '{}'; $old = Join-Path $env:LOCALAPPDATA 'Programs\\TP'; \
         $running = {{ Get-Process -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -like \"$dest\\*\" -or $_.Path -like \"$old\\*\" }} }}",
        destination().display()
    )
}

/// Unpacks Onyx. `report(fraction, what)` is called as files are written.
pub fn install(report: &dyn Fn(f64, &str)) -> Result<(), String> {
    let dest = destination();
    report(0.0, "Removing the previous version");
    if dest.exists() {
        // Windows: the folder's contents (the folder itself may be open in Explorer). macOS: the old bundle.
        let result = if cfg!(windows) {
            fs::read_dir(&dest).and_then(|entries| {
                entries.flatten().try_for_each(|e| if e.path().is_dir() { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) })
            })
        } else {
            fs::remove_dir_all(&dest)
        };
        result.map_err(|e| format!("Couldn't remove the old version in {}: {e}", dest.display()))?;
    }
    fs::create_dir_all(&dest).map_err(|e| format!("Couldn't create {}: {e}", dest.display()))?;

    unpack(PAYLOAD, &dest, &|done, name| report(0.02 + done * 0.9, name)).map_err(|e| format!("Couldn't unpack Onyx: {e}"))?;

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
    let script = format!(
        r#"$dest = '{dest}'
$shell = New-Object -ComObject WScript.Shell
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
foreach ($dir in @([Environment]::GetFolderPath('Desktop'), $startMenu)) {{
    Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $dir 'TP.lnk')
    $link = $shell.CreateShortcut((Join-Path $dir 'Onyx.lnk'))
    $link.TargetPath = Join-Path $dest 'Onyx.exe'
    $link.WorkingDirectory = $dest
    $link.IconLocation = (Join-Path $dest 'ui\icon.ico') + ',0'
    $link.Description = 'Onyx private browser'
    $link.Save()
}}
$oldDest = Join-Path $env:LOCALAPPDATA 'Programs\TP'
if (Test-Path $oldDest) {{
    Get-ChildItem $oldDest | Where-Object {{ $_.Name -ne 'profile' }} | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    if (-not (Get-ChildItem $oldDest)) {{ Remove-Item -Force $oldDest }}
}}"#,
        dest = dest.display().to_string().replace('\'', "''")
    );
    powershell(&script).map_err(|e| format!("Onyx is installed, but its shortcuts couldn't be added: {e}"))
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

/// Runs a PowerShell script without a console window. Err holds its error output.
fn powershell(script: &str) -> Result<(), String> {
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = command.output().map_err(|e| format!("could not start PowerShell: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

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
