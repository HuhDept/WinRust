//! Non-client handling for windows with an integrated title bar.
use super::*;
use windows_sys::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage};
use std::{cell::RefCell, collections::BTreeMap, ptr::null};
use windows_sys::Win32::{Foundation::*, UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*}};

const BTN_W: i32 = 46;
const BTN_H: i32 = 34;

thread_local! {
    /// (the caption button under the pointer, the one held down) as HT* codes, 0: none.
    static BTN: RefCell<BTreeMap<HWND, (u32, u32)>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn glyph(hit: u32, zoomed: bool) -> &'static str {
    match hit {
        HTMINBUTTON => "\u{E921}",
        HTMAXBUTTON if zoomed => "\u{E923}",
        HTMAXBUTTON => "\u{E922}",
        _ => "\u{E8BB}",
    }
}

/// The caption buttons from the left: hit code and rectangle (device px).
pub fn buttons(cw: i32, dpi: i32) -> [(u32, RECT); 3] {
    let p = |v: i32| v * dpi / 96;
    [HTMINBUTTON, HTMAXBUTTON, HTCLOSE].map(|h| {
        let k = match h {
            HTMINBUTTON => 3,
            HTMAXBUTTON => 2,
            _ => 1,
        };
        (h, RECT { left: cw - p(BTN_W * k), top: 0, right: cw - p(BTN_W * (k - 1)), bottom: p(BTN_H) })
    })
}

/// The right end of what may stand beside the caption buttons (device px).
pub fn title_right(cw: i32, dpi: i32) -> i32 {
    cw - (BTN_W * 3 + 10) * dpi / 96
}

pub fn within(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// WM_NCCALCSIZE: the client area keeps Windows' side and bottom borders (they resize) and takes the caption's place.
unsafe fn calc_size(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if wp == 0 {
            return DefWindowProcW(hwnd, WM_NCCALCSIZE, wp, lp);
        }
        let params = lp as *mut NCCALCSIZE_PARAMS;
        let proposed = (*params).rgrc[0];
        let res = DefWindowProcW(hwnd, WM_NCCALCSIZE, wp, lp);
        let mut r = (*params).rgrc[0];
        r.top = proposed.top;
        if IsZoomed(hwnd) != 0 {
            use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
            let dpi = GetDpiForWindow(hwnd);
            let dpi = if dpi == 0 { 96 } else { dpi };
            r.top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            // The proposed bounds can already be on another monitor during a move.
            let monitor = MonitorFromRect(&proposed, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                reserve_appbars(&mut r, info.rcMonitor, |edge| {
                    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, uEdge: edge, rc: info.rcMonitor, ..Default::default() };
                    SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) != 0
                });
            }
        }
        (*params).rgrc[0] = r;
        res
    }
}

/// Leave two physical pixels for reveal, counting any inset Windows already applied.
fn reserve_appbars(r: &mut RECT, screen: RECT, auto_hide: impl Fn(u32) -> bool) {
    if r.left < screen.left + 2 && auto_hide(ABE_LEFT) { r.left = screen.left + 2; }
    if r.top < screen.top + 2 && auto_hide(ABE_TOP) { r.top = screen.top + 2; }
    if r.right > screen.right - 2 && auto_hide(ABE_RIGHT) { r.right = screen.right - 2; }
    if r.bottom > screen.bottom - 2 && auto_hide(ABE_BOTTOM) { r.bottom = screen.bottom - 2; }
}

unsafe fn hit(hwnd: HWND, wp: WPARAM, lp: LPARAM, at: fn(i32, i32, i32, bool) -> u32) -> LRESULT {
    unsafe {
        let def = DefWindowProcW(hwnd, WM_NCHITTEST, wp, lp);
        if def != HTCLIENT as LRESULT {
            return def;
        }
        let mut pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
        ScreenToClient(hwnd, &mut pt);
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let zoomed = IsZoomed(hwnd) != 0;
        at(pt.x, pt.y, rc.right, zoomed) as LRESULT
    }
}

/// What the client point (x, y) is for Windows: a caption button, the top resize edge, the draggable caption or the page.
pub fn edge(dpi: i32, x: i32, y: i32, cw: i32, zoomed: bool) -> Option<u32> {
    let p = |v: i32| v * dpi / 96;
    if let Some((h, _)) = buttons(cw, dpi).iter().find(|(_, r)| within(r, x, y) && (zoomed || y >= p(4) || x >= cw - p(BTN_W))) {
        return Some(*h);
    }
    if !zoomed && y < p(6) {
        return Some(HTTOP);
    }
    None
}

pub fn button_state(hwnd: HWND) -> (u32, u32) {
    BTN.with_borrow(|buttons| buttons.get(&hwnd).copied().unwrap_or_default())
}

fn update_buttons(hwnd: HWND, state: (u32, u32)) -> bool {
    BTN.with_borrow_mut(|buttons| {
        let old = if state == (0, 0) { buttons.remove(&hwnd) } else { buttons.insert(hwnd, state) };
        old.unwrap_or_default() != state
    })
}

#[cfg(test)]
mod tests;

#[test]
fn caption_press_belongs_to_one_window() {
    let first = std::ptr::dangling_mut();
    let other = std::ptr::null_mut();
    assert!(update_buttons(first, (HTCLOSE, HTCLOSE)));
    assert_eq!(button_state(other), (0, 0));
    assert!(!update_buttons(other, (0, 0)));
    assert_eq!(button_state(first), (HTCLOSE, HTCLOSE));
    assert!(update_buttons(first, (0, 0)));
    assert_eq!(button_state(first), (0, 0));
}

/// The messages of the frame; None leaves the message to the window procedure.
/// # Safety
/// Forward only messages and parameters received by the window procedure.
pub unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, min: (i32, i32), at: fn(i32, i32, i32, bool) -> u32) -> Option<LRESULT> {
    let is_btn = |h: usize| matches!(h as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE);
    let set = |v: (u32, u32)| {
        if update_buttons(hwnd, v) {
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
    };
    unsafe {
        match msg {
            WM_NCDESTROY => {
                update_buttons(hwnd, (0, 0));
                None
            }
            WM_NCCALCSIZE => Some(calc_size(hwnd, wp, lp)),
            WM_NCHITTEST => Some(hit(hwnd, wp, lp, at)),
            WM_GETMINMAXINFO if lp != 0 => {
                let dpi = (GetDpiForWindow(hwnd) as i32).max(96);
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: min.0 * dpi / 96, y: min.1 * dpi / 96 };
                Some(0)
            }
            WM_NCMOUSEMOVE => {
                set((if is_btn(wp) { wp as u32 } else { 0 }, button_state(hwnd).1));
                let mut te = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut te);
                is_btn(wp).then_some(0)
            }
            WM_NCMOUSELEAVE => {
                set((0, 0));
                None
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                // A new caption drag also cancels any earlier press.
                let button = if is_btn(wp) { wp as u32 } else { 0 };
                set((button, button));
                is_btn(wp).then_some(0)
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                set((button_state(hwnd).0, 0));
                None
            }
            WM_LBUTTONUP => {
                set((0, 0));
                None
            }
            WM_NCLBUTTONUP => {
                let held = button_state(hwnd).1;
                if !is_btn(wp) {
                    set((0, 0));
                    return None;
                }
                set((wp as u32, 0));
                if held == wp as u32 {
                    let cmd = match held {
                        HTMINBUTTON => SC_MINIMIZE,
                        HTMAXBUTTON if IsZoomed(hwnd) != 0 => SC_RESTORE,
                        HTMAXBUTTON => SC_MAXIMIZE,
                        _ => SC_CLOSE,
                    };
                    PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
                }
                Some(0)
            }
            _ => None,
        }
    }
}

/// The client height in logical px: one step of Page Up / Page Down.
pub fn page_height(ch: i32, dpi: i32) -> i32 {
    (ch * 96 / dpi.max(1) - HEAD).max(1)
}

/// Right edge of the pane, top and bottom are already in device pixels.
pub fn scroll_indicator(edge: i32, top: i32, bottom: i32, dpi: i32) -> RECT {
    let right = edge - scrollbar::INSET * dpi / 96;
    RECT { left: right - (scrollbar::WIDTH * dpi / 96).max(1), top, right, bottom }
}

/// The thumb (device px) for a view scrolled by `scroll` of `max` (logical px); None when everything fits.
pub fn thumb(scroll: i32, max: i32, cw: i32, ch: i32, dpi: i32) -> Option<RECT> {
    let p = |v: i32| v * dpi / 96;
    let (top, len) = (p(HEAD + 6), ch - p(HEAD + 12));
    if max <= 0 || len <= p(40) {
        return None;
    }
    let page = page_height(ch, dpi);
    let h = ((len as i64 * page as i64 / (page + max) as i64) as i32).max(p(36));
    let y = top + ((len - h) as i64 * scroll.clamp(0, max) as i64 / max as i64) as i32;
    Some(scroll_indicator(cw, y, y + h, dpi))
}
