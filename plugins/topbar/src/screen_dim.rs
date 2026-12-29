//! Extra software screen dimmer: a click-through topmost black overlay spanning the virtual screen,
//! allowing brightness reduction below the monitor's hardware minimum alongside Windows Night Light.
#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use std::sync::atomic::{AtomicI32, Ordering};

/// Maximum software dimming percentage (85% opacity keeps the screen legible so the user can always turn it back).
pub(crate) const MAX_LEVEL: i32 = 85;
const DEFAULT_TOGGLE_LEVEL: i32 = 40;
const FILE_NAME: &str = "topbar-screen-dim.txt";

static LEVEL: AtomicI32 = AtomicI32::new(0);
static LAST_NONZERO: AtomicI32 = AtomicI32::new(DEFAULT_TOGGLE_LEVEL);

thread_local! {
    static OVERLAY: Cell<HWND> = const { Cell::new(null_mut()) };
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

/// Clamps a requested dim percentage to the safe `0..=MAX_LEVEL` range.
pub(crate) fn clamp_level(level: i32) -> i32 {
    level.clamp(0, MAX_LEVEL)
}

/// Converts a dim percentage (`0..=MAX_LEVEL`) into a Win32 layered-window alpha byte (`0..=217`).
pub(crate) fn alpha_of(level: i32) -> u8 {
    let pct = clamp_level(level) as f32;
    ((pct / 100.0) * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Normalized slider fraction in `0.0..=1.0` for `level` across `0..=MAX_LEVEL`.
pub(crate) fn fraction(level: i32) -> f32 {
    clamp_level(level) as f32 / MAX_LEVEL as f32
}

/// Current dim percentage (`0..=MAX_LEVEL`).
pub(crate) fn level() -> i32 {
    LEVEL.load(Ordering::Relaxed)
}

/// Loads any saved dim level and shows the overlay if non-zero.
pub(crate) unsafe fn init() {
    let saved = std::fs::read_to_string(options::appdata_file(FILE_NAME))
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .map(clamp_level)
        .unwrap_or(0);
    if saved > 0 {
        set(saved, false);
    }
}

/// Persists the current dim level to disk (`0` removes the file).
pub(crate) fn save() {
    let v = level();
    let path = options::appdata_file(FILE_NAME);
    if v <= 0 {
        let _ = std::fs::remove_file(path);
    } else {
        let _ = std::fs::write(path, format!("{v}\n"));
    }
}

/// Sets the extra dimming level (`0..=MAX_LEVEL`), updating the overlay immediately.
pub(crate) unsafe fn set(new_level: i32, persist: bool) -> bool {
    let v = clamp_level(new_level);
    let prev = LEVEL.swap(v, Ordering::Relaxed);
    if v > 0 {
        LAST_NONZERO.store(v, Ordering::Relaxed);
    }
    apply(v);
    if persist {
        save();
    }
    v != prev
}

/// Toggles between `0%` and the last non-zero dim level (default `40%`).
pub(crate) unsafe fn toggle() {
    let cur = level();
    let next = if cur > 0 { 0 } else { LAST_NONZERO.load(Ordering::Relaxed).clamp(1, MAX_LEVEL) };
    set(next, true);
}

/// Re-fits the overlay to the current virtual screen bounds after monitor/DPI changes.
pub(crate) unsafe fn refresh_bounds() {
    let hw = OVERLAY.get();
    if hw.is_null() || IsWindow(hw) == 0 {
        return;
    }
    let v = level();
    if v <= 0 {
        return;
    }
    let (x, y, w, h) = virtual_bounds();
    SetWindowPos(hw, insert_after_hwnd(), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

/// Destroys the overlay window cleanly on taskbar shutdown.
pub(crate) unsafe fn shutdown() {
    let hw = OVERLAY.replace(null_mut());
    if !hw.is_null() && IsWindow(hw) != 0 {
        DestroyWindow(hw);
    }
}

unsafe fn virtual_bounds() -> (i32, i32, i32, i32) {
    (
        GetSystemMetrics(SM_XVIRTUALSCREEN),
        GetSystemMetrics(SM_YVIRTUALSCREEN),
        GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
        GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
    )
}

/// Keeps the Quick Settings flyout crisp above the dimmer while open; otherwise sits topmost over all windows.
unsafe fn insert_after_hwnd() -> HWND {
    let fh = fly::active_hwnd();
    if !fh.is_null() && IsWindow(fh) != 0 && IsWindowVisible(fh) != 0 {
        fh
    } else {
        HWND_TOPMOST
    }
}

unsafe extern "system" fn overlay_proc(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(hw, &mut ps);
            if !dc.is_null() {
                FillRect(dc, &ps.rcPaint, GetStockObject(BLACK_BRUSH) as HBRUSH);
            }
            EndPaint(hw, &mut ps);
            0
        }
        _ => DefWindowProcW(hw, msg, wp, lp),
    }
}

unsafe fn ensure_window() -> HWND {
    let existing = OVERLAY.get();
    if !existing.is_null() && IsWindow(existing) != 0 {
        return existing;
    }
    let hi = GetModuleHandleW(null());
    let cls = wide("WinRustScreenDim");
    if !REGISTERED.replace(true) {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_proc),
            hInstance: hi,
            hbrBackground: GetStockObject(BLACK_BRUSH) as HBRUSH,
            lpszClassName: cls.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);
    }
    let (x, y, w, h) = virtual_bounds();
    let ex = WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let hw = CreateWindowExW(ex, cls.as_ptr(), null(), WS_POPUP, x, y, w, h, null_mut(), null_mut(), hi, null());
    if !hw.is_null() {
        // Keep screenshots and screen recordings clean instead of darkened by eye-comfort dimming.
        let _ = SetWindowDisplayAffinity(hw, WDA_EXCLUDEFROMCAPTURE);
        SetLayeredWindowAttributes(hw, 0, 0, LWA_ALPHA);
        OVERLAY.set(hw);
    }
    hw
}

unsafe fn apply(level: i32) {
    if level <= 0 {
        let hw = OVERLAY.get();
        if !hw.is_null() && IsWindow(hw) != 0 {
            ShowWindow(hw, SW_HIDE);
        }
        return;
    }
    let hw = ensure_window();
    if hw.is_null() {
        return;
    }
    let was_visible = IsWindowVisible(hw) != 0;
    SetLayeredWindowAttributes(hw, 0, alpha_of(level), LWA_ALPHA);
    if !was_visible {
        let (x, y, w, h) = virtual_bounds();
        SetWindowPos(hw, insert_after_hwnd(), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_alpha_and_fraction_stay_within_safe_bounds() {
        assert_eq!(clamp_level(-10), 0);
        assert_eq!(clamp_level(0), 0);
        assert_eq!(clamp_level(40), 40);
        assert_eq!(clamp_level(85), 85);
        assert_eq!(clamp_level(100), MAX_LEVEL);

        assert_eq!(alpha_of(0), 0);
        assert_eq!(alpha_of(50), 128);
        assert_eq!(alpha_of(85), 217);
        assert_eq!(alpha_of(100), 217);

        assert!((fraction(0) - 0.0).abs() < 1e-6);
        assert!((fraction(MAX_LEVEL) - 1.0).abs() < 1e-6);
    }
}
