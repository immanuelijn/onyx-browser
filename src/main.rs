// Linux, macOS (and unsandboxed Windows) entry point. Sandboxed Windows builds start in lib.rs instead.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(not(target_os = "macos"))]
fn main() {
    let args = cef::args::Args::new();
    std::process::exit(onyx::app::run(&args, std::ptr::null_mut()));
}

/// On macOS this same file is also each helper app (GPU, renderer...) inside
/// Onyx.app/Contents/Frameworks; their names end in "Helper ...".
#[cfg(target_os = "macos")]
fn main() {
    let exe = std::env::current_exe().expect("no executable path");
    let helper = exe.file_name().is_some_and(|n| n.to_string_lossy().contains(" Helper"));
    let args = cef::args::Args::new();
    #[cfg(feature = "sandbox")]
    let _sandbox = helper.then(|| {
        let mut sandbox = cef::sandbox::Sandbox::new();
        sandbox.initialize(args.as_main_args());
        sandbox
    });
    let loader = cef::library_loader::LibraryLoader::new(&exe, helper);
    assert!(loader.load(), "could not load the Chromium Embedded Framework");
    if !helper {
        onyx::mac::init();
    }
    let code = onyx::app::run(&args, std::ptr::null_mut());
    drop(loader);
    std::process::exit(code);
}
