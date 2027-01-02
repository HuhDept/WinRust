//! Integrated Windows 11 custom titlebar: renders app icon, full metadata title (name, index,
//! dimensions, file size, zoom, path) on the left and [Settings] [-] [□] [×] flush top-right,
//! keeping native DWM rounded corners, Aero Snap, resize grips, and Per-Monitor DPI scaling.
use crate::{APP, full, prefs, settings_ui, wide};
use std::{cell::Cell, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::DwmExtendFrameIntoClientArea,
        Gdi::*,
    },
    UI::{
        Controls::MARGINS,
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage},
        WindowsAndMessaging::*,
    },
};
use winrust_common::style::{icon_face, mix, rgb, sans_face};

const WM_MOUSELEAVE: u32 = 0x02A3;
pub(crate) const TITLE_H_DIP: i32 = 32;
pub(crate) const BTN_W_DIP: i32 = 46;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CapBtn { Settings, Min, Max, Close }

#[derive(Clone, Copy, Default)]
struct CapState {
    hot: Option<CapBtn>,
    down: Option<CapBtn>,
}
thread_local! { static CAP: Cell<CapState> = const { Cell::new(CapState { hot: None, down: None }) }; }

#[inline]
pub(crate) fn sc(v: i32, dpi: i32) -> i32 { (v * dpi + 48) / 96 }

/// Height in physical pixels reserved for the integrated titlebar (0 in F11 full screen).
pub(crate) fn height(hwnd: HWND) -> i32 {
    if full::on() { return 0; }
    let dpi = APP.with_borrow(|a| a.dpi.max(96));
    let _ = hwnd;
    sc(TITLE_H_DIP, dpi)
}

/// Extends DWM frame 1 px into client area so borderless WM_NCCALCSIZE keeps Win11 corners & shadow.
pub(crate) fn extend_frame(hwnd: HWND) {
    unsafe {
        let m = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
        DwmExtendFrameIntoClientArea(hwnd, &m);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct BarLayout {
    pub(crate) bar_h: i32,
    pub(crate) settings: RECT,
    pub(crate) min: RECT,
    pub(crate) max: RECT,
    pub(crate) close: RECT,
    pub(crate) text_right: i32,
}

pub(crate) fn layout(cw: i32, dpi: i32) -> BarLayout {
    let h = sc(TITLE_H_DIP, dpi);
    let bw = sc(BTN_W_DIP, dpi);
    let z = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if cw >= bw * 4 + sc(64, dpi) {
        let close = RECT { left: cw - bw, top: 0, right: cw, bottom: h };
        let max = RECT { left: close.left - bw, top: 0, right: close.left, bottom: h };
        let min = RECT { left: max.left - bw, top: 0, right: max.left, bottom: h };
        let settings = RECT { left: min.left - bw, top: 0, right: min.left, bottom: h };
        BarLayout { bar_h: h, settings, min, max, close, text_right: settings.left - sc(8, dpi) }
    } else if cw >= bw * 2 + sc(32, dpi) {
        let close = RECT { left: cw - bw, top: 0, right: cw, bottom: h };
        let settings = RECT { left: close.left - bw, top: 0, right: close.left, bottom: h };
        BarLayout { bar_h: h, settings, min: z, max: z, close, text_right: settings.left - sc(8, dpi) }
    } else {
        BarLayout { bar_h: h, settings: z, min: z, max: z, close: z, text_right: cw }
    }
}

pub(crate) fn hit_button(l: &BarLayout, x: i32, y: i32) -> Option<CapBtn> {
    let inside = |r: RECT| r.right > r.left && x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    if inside(l.close) { Some(CapBtn::Close) }
    else if inside(l.max) { Some(CapBtn::Max) }
    else if inside(l.min) { Some(CapBtn::Min) }
    else if inside(l.settings) { Some(CapBtn::Settings) }
    else { None }
}

pub(crate) fn inset_client_rect(r: &mut RECT, fx: i32, fy: i32, zoomed: bool) {
    r.left += fx;
    r.right -= fx;
    r.bottom -= fy;
    if zoomed { r.top += fy; }
}

fn hit_top_edge(x: i32, y: i32, width: i32, zoomed: bool, border: i32, bar_h: i32, on_btn: bool) -> u32 {
    if !zoomed && y < border {
        if x < border * 2 { return HTTOPLEFT; }
        if x >= width - border * 2 { return HTTOPRIGHT; }
        return HTTOP;
    }
    if y < bar_h {
        return if on_btn { HTCLIENT } else { HTCAPTION };
    }
    HTCLIENT
}

unsafe fn adjust_autohide_taskbar(h: HWND, r: &mut RECT) {
    unsafe {
        let mut abd: APPBARDATA = std::mem::zeroed();
        abd.cbSize = size_of::<APPBARDATA>() as u32;
        if (SHAppBarMessage(ABM_GETSTATE, &mut abd) & (ABS_AUTOHIDE as usize)) == 0 { return; }
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 { return; }
        for edge in [ABE_BOTTOM, ABE_TOP, ABE_LEFT, ABE_RIGHT] {
            let mut bar: APPBARDATA = std::mem::zeroed();
            bar.cbSize = size_of::<APPBARDATA>() as u32;
            bar.uEdge = edge;
            bar.rc = mi.rcMonitor;
            if SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut bar) != 0 {
                match edge {
                    ABE_BOTTOM => r.bottom -= 1,
                    ABE_TOP => r.top += 1,
                    ABE_LEFT => r.left += 1,
                    ABE_RIGHT => r.right -= 1,
                    _ => {}
                }
                break;
            }
        }
    }
}

/// Intercepts borderless frame & caption-button messages; `Some(res)` means fully handled.
pub(crate) unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if full::on() { return None; }
    unsafe {
        match msg {
            WM_NCCALCSIZE if wp != 0 => {
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                if style & WS_CAPTION != 0 {
                    let ncc = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                    let r = &mut ncc.rgrc[0];
                    let dpi = GetDpiForWindow(hwnd).max(96);
                    let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let fx = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + pad;
                    let fy = GetSystemMetricsForDpi(SM_CYFRAME, dpi) + pad;
                    let zoomed = IsZoomed(hwnd) != 0;
                    inset_client_rect(r, fx, fy, zoomed);
                    if zoomed { adjust_autohide_taskbar(hwnd, r); }
                    return Some(0);
                }
                None
            }
            WM_NCACTIVATE => {
                InvalidateRect(hwnd, null(), 0);
                Some(if IsIconic(hwnd) != 0 { DefWindowProcW(hwnd, msg, wp, lp) } else { DefWindowProcW(hwnd, msg, wp, -1) })
            }
            WM_NCHITTEST => {
                let res = DefWindowProcW(hwnd, msg, wp, lp);
                if res != HTCLIENT as isize { return Some(res); }
                let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
                ScreenToClient(hwnd, &mut pt);
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut cr);
                let dpi = APP.with_borrow(|a| a.dpi.max(96));
                let l = layout(cr.right, dpi);
                let on_btn = hit_button(&l, pt.x, pt.y).is_some();
                Some(hit_top_edge(pt.x, pt.y, cr.right, IsZoomed(hwnd) != 0, sc(4, dpi).max(4), l.bar_h, on_btn) as isize)
            }
            WM_MOUSEMOVE => {
                let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut cr);
                let dpi = APP.with_borrow(|a| a.dpi.max(96));
                let hit = hit_button(&layout(cr.right, dpi), x, y);
                let mut st = CAP.get();
                if st.hot != hit {
                    st.hot = hit;
                    CAP.set(st);
                    InvalidateRect(hwnd, null(), 0);
                    if hit.is_some() {
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        TrackMouseEvent(&mut t);
                    }
                }
                if st.down.is_some() || hit.is_some() { Some(0) } else { None }
            }
            WM_MOUSELEAVE => {
                let mut st = CAP.get();
                if st.hot.take().is_some() {
                    CAP.set(st);
                    InvalidateRect(hwnd, null(), 0);
                }
                None
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut cr);
                let dpi = APP.with_borrow(|a| a.dpi.max(96));
                let hit = hit_button(&layout(cr.right, dpi), x, y)?;
                if msg == WM_LBUTTONDOWN {
                    CAP.set(CapState { hot: Some(hit), down: Some(hit) });
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                Some(0)
            }
            WM_LBUTTONUP => {
                let down = CAP.get().down?;
                CAP.set(CapState { hot: None, down: None });
                if GetCapture() == hwnd { ReleaseCapture(); }
                let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut cr);
                let dpi = APP.with_borrow(|a| a.dpi.max(96));
                InvalidateRect(hwnd, null(), 0);
                if hit_button(&layout(cr.right, dpi), x, y) == Some(down) {
                    match down {
                        CapBtn::Settings => settings_ui::toggle(hwnd),
                        CapBtn::Min => { ShowWindow(hwnd, SW_MINIMIZE); }
                        CapBtn::Max => { ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE }); }
                        CapBtn::Close => { PostMessageW(hwnd, WM_CLOSE, 0, 0); }
                    }
                }
                Some(0)
            }
            WM_CAPTURECHANGED => {
                let mut st = CAP.get();
                if st.down.take().is_some() {
                    CAP.set(st);
                    InvalidateRect(hwnd, null(), 0);
                }
                None
            }
            _ => None,
        }
    }
}

/// Paints the custom Win11 titlebar into the shared backbuffer.
pub(crate) unsafe fn draw(dc: HDC, hwnd: HWND, cw: i32, dpi: i32) {
    if full::on() || cw <= 0 { return; }
    let (title_txt, p) = APP.with_borrow(|a| (a.last_title.clone(), prefs::effective_theme(&a.prefs).1));
    let l = layout(cw, dpi);
    let active = unsafe { GetForegroundWindow() == hwnd };
    let st = CAP.get();
    let settings_open = settings_ui::is_open();
    unsafe {
        let bar_rc = RECT { left: 0, top: 0, right: cw, bottom: l.bar_h };
        let bg = CreateSolidBrush(p.bg);
        FillRect(dc, &bar_rc, bg);
        DeleteObject(bg as _);
        // subtle 1 px bottom hairline separating titlebar from image canvas
        let sep = CreateSolidBrush(p.line);
        FillRect(dc, &RECT { left: 0, top: l.bar_h - 1, right: cw, bottom: l.bar_h }, sep);
        DeleteObject(sep as _);

        // App icon on the left
        let ico_px = sc(16, dpi);
        let ico_x = sc(10, dpi);
        let ico_y = (l.bar_h - ico_px) / 2;
        let hicon = SendMessageW(hwnd, WM_GETICON, ICON_SMALL as usize, 0) as HICON;
        if !hicon.is_null() {
            DrawIconEx(dc, ico_x, ico_y, hicon, ico_px, ico_px, 0, null_mut(), DI_NORMAL);
        }

        // Title text (clipped strictly before Settings gear button)
        let text_left = ico_x + ico_px + sc(8, dpi);
        if l.text_right > text_left + sc(24, dpi) {
            let f_title = CreateFontW(-sc(12, dpi), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr());
            let old = SelectObject(dc, f_title as _);
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, if active { p.text } else { p.dim });
            let mut tr = RECT { left: text_left, top: 0, right: l.text_right, bottom: l.bar_h };
            DrawTextW(dc, wide(&title_txt).as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            SelectObject(dc, old);
            DeleteObject(f_title as _);
        }

        // Right caption buttons: [Settings] [-] [□] [×]
        let zoomed = IsZoomed(hwnd) != 0;
        let f_ico = CreateFontW(-sc(11, dpi), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(icon_face()).as_ptr());
        let old = SelectObject(dc, f_ico as _);
        SetBkMode(dc, TRANSPARENT as _);
        let fg_base = if active { p.text } else { p.dim };
        for (btn, r, glyph) in [
            (CapBtn::Settings, l.settings, "\u{E713}"),
            (CapBtn::Min, l.min, "\u{E921}"),
            (CapBtn::Max, l.max, if zoomed { "\u{E923}" } else { "\u{E922}" }),
            (CapBtn::Close, l.close, "\u{E8BB}"),
        ] {
            if r.right <= r.left { continue; }
            let hot = st.hot == Some(btn);
            let down = st.down == Some(btn);
            let is_set_active = btn == CapBtn::Settings && settings_open;
            let (fill_col, fg) = if btn == CapBtn::Close && (hot || down) {
                (if down { rgb(178, 36, 24) } else { rgb(196, 43, 28) }, rgb(255, 255, 255))
            } else if down {
                (p.active, p.text)
            } else if is_set_active {
                (mix(p.bg, p.accent, 0.22), p.accent)
            } else if hot {
                (p.hover, p.text)
            } else {
                (p.bg, fg_base)
            };
            if fill_col != p.bg {
                let br = CreateSolidBrush(fill_col);
                FillRect(dc, &r, br);
                DeleteObject(br as _);
            }
            SetTextColor(dc, fg);
            let mut tr = r;
            DrawTextW(dc, wide(glyph).as_ptr(), -1, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        SelectObject(dc, old);
        DeleteObject(f_ico as _);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_button_sits_directly_left_of_minimize_and_never_overlaps_title() {
        let l = layout(1280, 96);
        assert_eq!((l.close.left, l.close.right), (1234, 1280));
        assert_eq!((l.max.left, l.max.right), (1188, 1234));
        assert_eq!((l.min.left, l.min.right), (1142, 1188));
        assert_eq!((l.settings.left, l.settings.right), (1096, 1142));
        assert_eq!(l.settings.right, l.min.left);
        assert!(l.text_right < l.settings.left);
        assert_eq!(hit_button(&l, 1110, 16), Some(CapBtn::Settings));
        assert_eq!(hit_button(&l, 1160, 16), Some(CapBtn::Min));
        assert_eq!(hit_button(&l, 1200, 16), Some(CapBtn::Max));
        assert_eq!(hit_button(&l, 1260, 16), Some(CapBtn::Close));
        assert_eq!(hit_button(&l, 500, 16), None);
    }

    #[test]
    fn hit_top_edge_keeps_buttons_clickable_and_titlebar_draggable() {
        assert_eq!(hit_top_edge(500, 16, 1280, false, 4, 32, false), HTCAPTION);
        assert_eq!(hit_top_edge(1110, 16, 1280, false, 4, 32, true), HTCLIENT);
        assert_eq!(hit_top_edge(500, 2, 1280, false, 4, 32, false), HTTOP);
        assert_eq!(hit_top_edge(2, 2, 1280, false, 4, 32, false), HTTOPLEFT);
        assert_eq!(hit_top_edge(1278, 2, 1280, false, 4, 32, false), HTTOPRIGHT);
        assert_eq!(hit_top_edge(500, 2, 1280, true, 4, 32, false), HTCAPTION);
    }
}
