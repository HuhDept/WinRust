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
mod catalog_names;
mod dot_scope;
mod engine;
#[cfg(windows)]
mod mailbox;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod theme;

#[cfg(windows)]
fn main() {
    ui_language::load();
    winrust_common::dpi::per_monitor_aware_v2();
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Voice Input requires Windows.");
}
