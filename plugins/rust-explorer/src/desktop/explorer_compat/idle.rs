//! Separate, embedded executable. No shell, windows, COM, timers, files, or application initialization.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    // The desktop parent alone owns the write end. EOF also arrives when that parent is terminated or crashes.
    let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
}
