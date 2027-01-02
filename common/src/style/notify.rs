//! Cross-process style broadcast messages and cache invalidation on reload.
//!
//! `reload()` re-reads every cached look and refreshes the system theme snapshot first, so a repaint
//! after a broadcast already sees the DWM colourisation, high-contrast flag, and tier inputs the OS
//! announced. `broadcast()` is also what the system-theme listener sends, and only when the snapshot
//! changed (`sys_ctx::refresh_if_theme_changed`).
use std::ptr::null_mut;
use std::sync::{OnceLock, atomic::{AtomicU32, Ordering::Relaxed}};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::{
        ChangeWindowMessageFilterEx, HWND_BROADCAST, MSGFLT_ALLOW, PostMessageW,
        RegisterWindowMessageW, SendNotifyMessageW, WM_DWMCOLORIZATIONCOLORCHANGED,
        WM_SETTINGCHANGE, WM_THEMECHANGED,
    },
};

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

/// Registered broadcast message `WinRust_ThemeReload` carrying a packed 64-bit generation counter.
pub fn theme_reload_msg() -> u32 {
    static M: OnceLock<u32> = OnceLock::new();
    *M.get_or_init(|| {
        let n: Vec<u16> = "WinRust_ThemeReload\0".encode_utf16().collect();
        unsafe { RegisterWindowMessageW(n.as_ptr()) }
    })
}

fn mica_changed_msg() -> u32 {
    static M: OnceLock<u32> = OnceLock::new();
    *M.get_or_init(|| {
        let n: Vec<u16> = format!("{}\0", crate::materials::mica_cache::MICA_CHANGED_MSG)
            .encode_utf16()
            .collect();
        unsafe { RegisterWindowMessageW(n.as_ptr()) }
    })
}

/// Packs a `u64` theme generation into `(WPARAM, LPARAM)` integer-only message parameters.
#[inline]
pub const fn pack_generation(generation: u64) -> (WPARAM, LPARAM) {
    ((generation & 0xFFFF_FFFF) as WPARAM, ((generation >> 32) & 0xFFFF_FFFF) as LPARAM)
}

/// Reconstructs a `u64` theme generation from `(WPARAM, LPARAM)` produced by `pack_generation`.
#[inline]
pub const fn unpack_generation(wp: WPARAM, lp: LPARAM) -> u64 {
    ((wp as u64) & 0xFFFF_FFFF) | (((lp as u64) & 0xFFFF_FFFF) << 32)
}

/// Broadcasts `WinRust_ThemeReload` asynchronously via `SendNotifyMessageW` with integer-only payload.
pub fn broadcast_theme_reload(generation: u64) {
    let m = theme_reload_msg();
    if m == 0 {
        return;
    }
    let (wp, lp) = pack_generation(generation);
    unsafe {
        let _ = SendNotifyMessageW(HWND_BROADCAST, m, wp, lp);
    }
}

/// Allows `WinRust_ThemeReload` and `WinRust.MicaChanged` across UIPI boundaries for `hwnd`.
pub fn allow_theme_reload_uipi(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    for m in [theme_reload_msg(), mica_changed_msg()] {
        if m != 0 {
            unsafe {
                let _ = ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, null_mut());
            }
        }
    }
}

/// Pure classifier for `WM_SETTINGCHANGE` section strings that affect theme/accent/tray appearance.
pub fn is_theme_setting_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("ImmersiveColorSet")
        || name.eq_ignore_ascii_case("UserColorPreference")
        || name.eq_ignore_ascii_case("TraySettings")
}

/// Returns `true` when `(msg, wp, lp)` is a Windows or WinRust theme-change notification.
pub fn is_theme_change_msg(message: u32, _wp: WPARAM, lp: LPARAM) -> bool {
    if message == WM_THEMECHANGED || message == WM_DWMCOLORIZATIONCOLORCHANGED {
        return true;
    }
    let reload_m = theme_reload_msg();
    if reload_m != 0 && message == reload_m {
        return true;
    }
    if message == WM_SETTINGCHANGE {
        if lp == 0 {
            return true;
        }
        let ptr = lp as *const u16;
        let mut len = 0usize;
        unsafe {
            while len < 64 && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            return is_theme_setting_name(&s);
        }
    }
    false
}

/// The message that opens the bar's settings window, for WinRust Settings (#2177). 0 when Windows gave none.
pub fn bar_settings_msg() -> u32 {
    static M: OnceLock<u32> = OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW("WinRustBarSettings\0".encode_utf16().collect::<Vec<u16>>().as_ptr()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_and_unpack_generation_round_trips_extremes() {
        for g in [0u64, 1, 42, u32::MAX as u64, (u32::MAX as u64) + 1, 0x0123_4567_89AB_CDEF, u64::MAX] {
            let (wp, lp) = pack_generation(g);
            assert_eq!(unpack_generation(wp, lp), g, "round-trip failed for {g:#x}");
        }
    }

    #[test]
    fn theme_change_msg_recognizes_os_messages_and_setting_names() {
        assert!(is_theme_change_msg(WM_THEMECHANGED, 0, 0));
        assert!(is_theme_change_msg(WM_DWMCOLORIZATIONCOLORCHANGED, 0, 0));
        assert!(is_theme_change_msg(WM_SETTINGCHANGE, 0, 0));
        assert!(is_theme_setting_name("ImmersiveColorSet"));
        assert!(is_theme_setting_name("UserColorPreference"));
        assert!(is_theme_setting_name("TraySettings"));
        assert!(!is_theme_setting_name("Environment"));
        assert!(!is_theme_change_msg(0x000F /* WM_PAINT */, 0, 0));
    }
}
