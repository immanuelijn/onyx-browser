// Windows: Onyx's icon for Onyx-Setup.exe (Explorer, taskbar, the setup window), compiled with
// llvm-rc, which comes with the clang that cargo-xwin uses.
fn main() {
    println!("cargo:rerun-if-changed=../ui/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/icon.ico");
    let rc = out.join("setup.rc");
    std::fs::write(&rc, format!("1 ICON \"{}\"\n", icon.display().to_string().replace('\\', "/"))).unwrap();
    let res = out.join("setup.res");
    let status = std::process::Command::new("llvm-rc").arg("/fo").arg(&res).arg(&rc).status();
    assert!(status.is_ok_and(|s| s.success()), "llvm-rc failed: is LLVM's bin folder on PATH?");
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
