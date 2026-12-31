//! Onyx: a private Rust browser on the Chromium Embedded Framework.

pub mod app;
mod browser;
mod client;
mod default_browser;
mod google;
mod menus;
mod migrate;
mod passwords;
mod activity;
mod proxy_relay;
mod renderer;
pub mod links;
pub mod shields;
mod store;
#[cfg(target_os = "macos")]
pub mod mac;

/// Windows sandbox entry: CEF's bootstrap (shipped as Onyx.exe) loads onyx.dll and calls this.
#[cfg(all(target_os = "windows", feature = "sandbox"))]
#[unsafe(no_mangle)]
unsafe extern "C" fn RunWinMain(
    instance: cef::sys::HINSTANCE,
    _command_line: *const u8,
    _command_show: i32,
    sandbox_info: *mut u8,
) -> i32 {
    let args = cef::args::Args::from(cef::MainArgs { instance });
    app::run(&args, sandbox_info)
}
