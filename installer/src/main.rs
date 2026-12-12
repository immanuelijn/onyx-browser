// TP-Setup.exe: carries TP's files and runs install.ps1 with Windows' built-in PowerShell.
use std::{env, fs, io, process::Command};

// Built by package.sh: the contents of app/ (TP.exe, TP.dll, CEF runtime, ui/).
const PAYLOAD: &[u8] = include_bytes!("../payload.zip");
const SCRIPT: &str = include_str!("../../setup/install.ps1");

fn main() {
    println!("TP (True Privacy) setup\n");
    if let Err(e) = run() {
        eprintln!("\nSetup failed: {e}");
    }
    println!("\nPress Enter to close.");
    let _ = io::stdin().read_line(&mut String::new());
}

fn run() -> Result<(), String> {
    let dir = env::temp_dir().join("tp-setup");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let payload = dir.join("payload.zip");
    let script = dir.join("install.ps1");
    fs::write(&payload, PAYLOAD).map_err(|e| e.to_string())?;
    fs::write(&script, SCRIPT).map_err(|e| e.to_string())?;

    let status = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .env("TP_PAYLOAD", &payload)
        .status()
        .map_err(|e| format!("could not start PowerShell: {e}"))?;
    let _ = fs::remove_dir_all(&dir);
    if status.success() { Ok(()) } else { Err("see the message above.".into()) }
}
