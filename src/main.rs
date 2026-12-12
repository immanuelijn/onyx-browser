// Linux (and unsandboxed Windows) entry point. Sandboxed Windows builds start in lib.rs instead.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    let args = cef::args::Args::new();
    std::process::exit(onyx::app::run(&args, std::ptr::null_mut()));
}
