#![cfg_attr(windows, windows_subsystem = "windows")]

#[macro_use]
extern crate winrust_common;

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
#[cfg(windows)]
mod native;
mod providers;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod tiny;

#[cfg(windows)]
fn main() {
    theme::enable_dpi();
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Voice Input requires Windows.");
}
