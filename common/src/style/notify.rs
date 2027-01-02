//! Cross-process style broadcast messages and cache invalidation on reload.
//!
//! `reload()` re-reads every cached look and refreshes the system theme snapshot first, so a repaint
//! after a broadcast already sees the DWM colourisation, high-contrast flag, and tier inputs the OS
//! announced. `broadcast()` is also what the system-theme listener sends, and only when the snapshot
//! changed (`sys_ctx::refresh_if_theme_changed`).
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW, RegisterWindowMessageW};

/// Re-read every cached value on the next call (invoked when another program broadcasts a look change).
pub fn reload() {
    super::atmos::reload();
    super::transparency::reload();
    super::invalidate_bar();
    super::invalidate_glass();
    super::screens::invalidate();
    super::invalidate_colors();
    super::invalidate_fonts();
    super::invalidate_corners();
    super::overrides_io::invalidate_overrides();
    super::sys_ctx::refresh_system_theme_context();
    super::reload_manual_style();
    if super::windows_looks::reload() {
        super::invalidate_colors();
        super::invalidate_opacity();
    }
}

/// Notify windows after the effective look changes.
pub fn broadcast() {
    crate::terminal::sync();
    unsafe { PostMessageW(HWND_BROADCAST, msg(), 0, 0) };
}

/// The broadcast message a window gets when the style changed: call `reload()` and repaint.
pub fn msg() -> u32 {
    static M: AtomicU32 = AtomicU32::new(0);
    match M.load(Relaxed) {
        0 => {
            let n: Vec<u16> = "WinRustStyleChanged\0".encode_utf16().collect();
            let m = unsafe { RegisterWindowMessageW(n.as_ptr()) };
            M.store(m, Relaxed);
            m
        }
        m => m,
    }
}

/// The message that opens the bar's settings window, for WinRust Settings (#2177). 0 when Windows gave none.
pub fn bar_settings_msg() -> u32 {
    static M: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW("WinRustBarSettings\0".encode_utf16().collect::<Vec<u16>>().as_ptr()) })
}
