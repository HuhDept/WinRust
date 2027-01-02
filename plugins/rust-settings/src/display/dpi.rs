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
            fit_text(hwnd);
            sync_fields(hwnd);
            frame(hwnd);
            refresh_page(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        0
    }
}

pub(crate) fn sync_fields(hwnd: HWND) {
    unsafe {
        let (font, ed, dpi) = APP.with_borrow(|a| (a.fonts[0], a.edit, a.dpi));
        for ctrl in [ed as HWND, GetDlgItem(hwnd, APP_SEARCH), GetDlgItem(hwnd, sidebar::NAV_SEARCH)] {
            if !ctrl.is_null() && IsWindow(ctrl) != 0 {
                SendMessageW(ctrl, WM_SETFONT, font as WPARAM, 1);
            }
        }
        place_edits(hwnd, dpi);
    }
}

/// Scale text and its hit targets together. Use as much of the requested
/// enlargement as fits while keeping the two-column minimum usable.
fn fitted(dpi: i32, factor: f64, width: i32, height: i32) -> i32 {
    let limit = (width * 96 / chrome::MIN.0).min(height * 96 / chrome::MIN.1);
    ((dpi as f64 * factor).round() as i32).clamp(dpi, limit.max(dpi))
}

pub(crate) fn fit_text(hwnd: HWND) {
    if mini::active() { return; }
    let mut r = RECT::default();
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    if dpi == 0 || unsafe { GetClientRect(hwnd, &mut r) } == 0 || r.right <= 0 || r.bottom <= 0 { return; }
    let next = fitted(dpi, accessibility::text_scale(), r.right, r.bottom);
    if APP.with_borrow(|a| a.dpi != next) {
        APP.with_borrow_mut(|a| a.dpi = next);
        refresh_fonts();
        sync_fields(hwnd);
        APP.with_borrow_mut(|a| sidebar::reveal(a, r.bottom));
    }
}

#[test]
fn enlarged_text_tracks_monitor_dpi_and_available_space() {
    assert_eq!(fitted(96, 1.25, 1010, 740), 120);
    assert_eq!(fitted(144, 1.25, 1515, 1110), 180);
    assert_eq!(fitted(96, 2.0, 680, 440), 96);
    assert_eq!(fitted(96, 2.0, 1920, 1080), 192);
}
