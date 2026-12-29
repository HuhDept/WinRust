#![cfg_attr(windows, windows_subsystem = "windows")]

extern crate winrust_common;

#[macro_use]
mod ui_language;
mod translations;

#[cfg(all(windows, not(target_pointer_width = "64")))]
compile_error!("Voice Input currently supports 64-bit Windows only.");

#[cfg(windows)]
mod accessibility;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod audio;
mod catalog;
mod download;
mod hf;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod mailbox;
mod providers;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod vosk;
#[cfg(windows)]
mod whisper;

#[cfg(windows)]
fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "--validate-hf-model") {
        let valid = args.next().is_some_and(|p| vosk::validate_child(std::path::Path::new(&p)));
        std::process::exit(if valid { 0 } else { 1 });
    }
    ui_language::load();
    winrust_common::dpi::per_monitor_aware_v2();
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Voice Input requires Windows.");
}
