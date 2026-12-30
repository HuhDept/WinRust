//! Mirrored flyout coordinates and a standalone taskbar preview.
use super::*;

pub(crate) unsafe fn mirrored(hwnd: HWND) -> bool {
    unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYOUTRTL != 0 }
}

pub(crate) unsafe fn screen_point_to_client(hwnd: HWND, p: &mut POINT) -> i32 {
    if unsafe { IsWindow(hwnd) } == 0 { return 0; }
    unsafe { MapWindowPoints(null_mut(), hwnd, p, 1) };
    1
}

/// Exercises the regular taskbar painter in an ordinary window without
/// registering an appbar, replacing the tray, or installing hooks.
pub(super) unsafe fn preview_bar() {
    unsafe extern "system" fn wnd(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_PAINT => unsafe { paint(hwnd); 0 }
            WM_MOUSEMOVE => unsafe {
                HOT.set(hit(hwnd, lp as i16 as i32, (lp >> 16) as i16 as i32));
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_TIMER => unsafe { InvalidateRect(hwnd, null(), 0); 0 }
            WM_DESTROY => unsafe { PostQuitMessage(0); 0 }
            _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
    }
    if vert() || style().glass() || mac_dock() { unsafe { PostQuitMessage(1); } return; }
    unsafe {
        let hi = GetModuleHandleW(null());
        let class = wide("WinRustTaskbarPreview");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wnd), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..zeroed() });
        let hwnd = CreateWindowExW(WS_EX_LAYERED, class.as_ptr(), class.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU, barmon::left() + sc(20), barmon::top() + sc(40),
            barmon::width() - sc(40), bar_h() + GetSystemMetrics(SM_CYCAPTION) + 2 * GetSystemMetrics(SM_CYFIXEDFRAME),
            null_mut(), null_mut(), hi, null());
        if hwnd.is_null() { PostQuitMessage(1); return; }
        BTNS.with_borrow_mut(|btns| {
            for icon in [null_mut(), LoadIconW(null_mut(), IDI_APPLICATION), LoadIconW(null_mut(), IDI_INFORMATION)] {
                btns.push(Btn { pin: None, wins: Vec::new(), icon, mon: 0, title: String::new() });
            }
        });
        layer(hwnd, bar_alpha() < 255);
        ShowWindow(hwnd, SW_SHOWNORMAL);
    }
}

pub(crate) fn message_flags() -> u32 {
    if winrust_common::lang().is_rtl() { MB_RTLREADING | MB_RIGHT } else { 0 }
}
