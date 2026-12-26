//! Runtime display-scale changes (`WM_DPICHANGED`) for the per-monitor DPI aware settings window.

use crate::*;
use std::ptr::null_mut;

/// Handles `WM_DPICHANGED`: Windows Settings, the Display page or the monitor's own setting changed the scale.
/// The process is per-monitor DPI aware, so the window rescales its own fonts, layout and frame.
pub(crate) unsafe fn changed(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let dpi = (wp & 0xFFFF) as i32;
        if dpi > 0 {
            APP.with_borrow_mut(|a| a.dpi = dpi);
            refresh_fonts();
            if lp != 0 {
                let r = *(lp as *const RECT);
                SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            frame(hwnd);
            refresh_page(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        0
    }
}
