//! The mirrored taskbar and flyouts of a right-to-left language, and a standalone taskbar preview.
//!
//! The bar's layout, hit test and painters know only positions from its start; Windows mirrors the window. Whatever turns
//! such a position into a place on the screen (tips, menus, flyouts, the tray's rectangles) goes through `on_screen`.
use super::*;

/// The horizontal bars start at the right of the screen, as Windows' own taskbar does in Hebrew. A side bar has no left and
/// right to swap; the glass styles draw straight into the pixels of the picture and keep their direction, as their flyouts do.
pub(crate) fn bar_mirrored() -> bool {
    mirrors(vert(), mac_dock())
}

fn mirrors(vertical: bool, dock: bool) -> bool {
    winrust_common::lang!().is_rtl() && !vertical && !dock && !style().glass()
}

/// `x`, counted from the start of something `w` wide, counted from its left edge.
fn flip(x: i32, w: i32, mirrored: bool) -> i32 {
    if mirrored { w - x } else { x }
}

/// How far from the left end of a bar `w` wide the edge or middle is that the layout puts at `x`.
pub(crate) fn on_screen(x: i32, w: i32) -> i32 {
    flip(x, w, bar_mirrored())
}

/// The same for a second bar or an extra panel: each stands on its own edge, so its window says which way it runs.
pub(crate) unsafe fn on_screen_of(hwnd: HWND, x: i32, w: i32) -> i32 {
    flip(x, w, unsafe { mirrored(hwnd) })
}

/// Left edge of a panel `w` wide that would open at `x` between `left` and `right`: the panels open over what they belong to.
pub(crate) fn panel_x(x: i32, w: i32, (left, right): (i32, i32)) -> i32 {
    if bar_mirrored() { left + right - x - w } else { x }
}

/// Mirrors a bar's window or takes that back when the language, the style or its edge changed. Before BeginPaint:
/// its DC follows.
pub(crate) unsafe fn sync_bar(hwnd: HWND) {
    let want = mirrors(crate::second::edge_of(hwnd).is_vert(), crate::second::use_dock(hwnd));
    unsafe {
        if mirrored(hwnd) != want { set_mirrored(hwnd, want); }
    }
}

/// The bar's popups (tip, tray overflow, previews, Alt+Tab, clipboard, emoji) read like the language; their
/// window procedures call this first, so a popup is mirrored by the time it is placed. The Mac glass draws pixels itself.
pub(crate) unsafe fn sync_popup(hwnd: HWND, msg: u32) {
    if msg != windows_sys::Win32::UI::WindowsAndMessaging::WM_WINDOWPOSCHANGING { return; }
    let want = winrust_common::lang!().is_rtl() && !mac();
    unsafe {
        if mirrored(hwnd) != want { set_mirrored(hwnd, want); }
    }
}

/// Where DWM has to put a thumbnail that belongs at `r` of `host`: it does not mirror with the window.
pub(crate) unsafe fn thumbnail_rect(host: HWND, r: RECT) -> RECT {
    unsafe {
        if !mirrored(host) { return r; }
        let mut c: RECT = zeroed();
        GetClientRect(host, &mut c);
        RECT { left: c.right - r.right, right: c.right - r.left, ..r }
    }
}

pub(crate) unsafe fn set_mirrored(hwnd: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_LAYOUTRTL as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, if on { ex | flag } else { ex & !flag });
        InvalidateRect(hwnd, null(), 0);
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_of_a_mirrored_bar_is_at_its_right_end() {
        assert_eq!([0, 40, 1920].map(|x| flip(x, 1920, false)), [0, 40, 1920]);
        assert_eq!([0, 40, 1920].map(|x| flip(x, 1920, true)), [1920, 1880, 0]);
    }

    #[test]
    fn a_rectangle_of_a_mirrored_window_lands_where_it_is_seen() {
        unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), null(), WS_POPUP, -30000, -30000, 200, 40, null_mut(), null_mut(), null_mut(), null());
            let r = RECT { left: 10, top: 5, right: 34, bottom: 29 };
            let seen = |r: RECT| (r.left + 30000, r.top + 30000, r.right + 30000, r.bottom + 30000);
            assert_eq!(seen(tray::client_to_screen(w, r)), (10, 5, 34, 29));
            set_mirrored(w, true);
            assert!(mirrored(w));
            assert_eq!(seen(tray::client_to_screen(w, r)), (166, 5, 190, 29));
            DestroyWindow(w);
        }
    }
}
