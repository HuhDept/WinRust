//! Settings flyout drawer anchored under the titlebar Settings gear button.
//! All options apply live, persist in HKCU\Software\WinRust\PhotoView, scale per-monitor DPI,
//! and adapt automatically to Light / Dark / Auto themes.
use crate::{APP, frame, load, prefs::{self, CanvasBg, Prefs, ThemeMode}, title, titlebar, wide};
use std::{cell::Cell, ptr::null};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};
use winrust_common::{style::{mix, rgb, sans_face}, tr};

const PANEL_W_DIP: i32 = 324;
const HEADER_H_DIP: i32 = 38;
const ROW_H_DIP: i32 = 36;
const PAD_DIP: i32 = 12;
const MARGIN_DIP: i32 = 8;
const ITEM_COUNT: usize = 10;

#[derive(Clone, Copy, Default)]
struct State {
    open: bool,
    hot: Option<usize>,
    scroll: i32,
}
thread_local! { static UI: Cell<State> = const { Cell::new(State { open: false, hot: None, scroll: 0 }) }; }

pub(crate) fn is_open() -> bool { UI.get().open }

pub(crate) fn close(hwnd: HWND) {
    let mut s = UI.get();
    if s.open {
        s.open = false;
        s.hot = None;
        s.scroll = 0;
        UI.set(s);
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

pub(crate) fn toggle(hwnd: HWND) {
    let mut s = UI.get();
    s.open = !s.open;
    s.hot = None;
    s.scroll = 0;
    UI.set(s);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

fn sc(v: i32, dpi: i32) -> i32 { (v * dpi + 48) / 96 }

pub(crate) fn panel_rect(cw: i32, ch: i32, top: i32, dpi: i32) -> (RECT, i32) {
    let margin = sc(MARGIN_DIP, dpi);
    let w = sc(PANEL_W_DIP, dpi).min((cw - margin * 2).max(sc(220, dpi)));
    let content_h = sc(HEADER_H_DIP + PAD_DIP, dpi) + sc(ROW_H_DIP, dpi) * ITEM_COUNT as i32;
    let avail_h = (ch - top - margin * 2).max(sc(120, dpi));
    let h = content_h.min(avail_h);
    let right = (cw - margin).max(w);
    let left = (right - w).max(0);
    let r = RECT { left, top: top + margin, right, bottom: top + margin + h };
    (r, (content_h - h).max(0))
}

fn row_at(r: RECT, dpi: i32, scroll: i32, x: i32, y: i32) -> Option<usize> {
    if x < r.left || x >= r.right || y < r.top || y >= r.bottom { return None; }
    let body_top = r.top + sc(HEADER_H_DIP, dpi);
    if y < body_top { return None; }
    let idx = (y - body_top + scroll) / sc(ROW_H_DIP, dpi).max(1);
    usize::try_from(idx).ok().filter(|&i| i < ITEM_COUNT)
}

fn pt_in(r: RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

/// Handles mouse/wheel/Escape input while the settings panel is open.
pub(crate) unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if !is_open() { return None; }
    let (cw, ch, top, dpi) = unsafe {
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut cr);
        (cr.right, cr.bottom, titlebar::height(hwnd), APP.with_borrow(|a| a.dpi.max(96)))
    };
    let (pr, max_scroll) = panel_rect(cw, ch, top, dpi);
    match msg {
        WM_KEYDOWN if wp == 0x1B => { close(hwnd); Some(0) } // VK_ESCAPE
        WM_MOUSEMOVE => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
            let mut s = UI.get();
            let hit = row_at(pr, dpi, s.scroll, x, y);
            if s.hot != hit {
                s.hot = hit;
                UI.set(s);
                unsafe { InvalidateRect(hwnd, null(), 0) };
            }
            pt_in(pr, x, y).then_some(0)
        }
        WM_MOUSEWHEEL => {
            let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: (lp >> 16) as i16 as i32 };
            unsafe { ScreenToClient(hwnd, &mut pt) };
            if !pt_in(pr, pt.x, pt.y) { return None; }
            let delta = (wp >> 16) as i16 as i32;
            let mut s = UI.get();
            s.scroll = (s.scroll - delta * sc(ROW_H_DIP, dpi) / 120).clamp(0, max_scroll);
            UI.set(s);
            unsafe { InvalidateRect(hwnd, null(), 0) };
            Some(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
            if !pt_in(pr, x, y) {
                close(hwnd);
                return Some(0);
            }
            if msg == WM_LBUTTONDOWN
                && let Some(idx) = row_at(pr, dpi, UI.get().scroll, x, y) {
                apply_row(hwnd, idx);
            }
            Some(0)
        }
        WM_RBUTTONDOWN | WM_RBUTTONUP => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
            if !pt_in(pr, x, y) { close(hwnd); return None; }
            Some(0)
        }
        _ => None,
    }
}

fn apply_row(hwnd: HWND, idx: usize) {
    let mut need_frame = false;
    let mut need_title = false;
    let mut need_reload_alpha = false;
    APP.with_borrow_mut(|a| {
        match idx {
            0 => {
                a.prefs.free_zoom = !a.prefs.free_zoom;
                if !a.prefs.free_zoom {
                    (a.zoom, a.off) = (None, (0.0, 0.0));
                    need_title = true;
                }
            }
            1 => { a.prefs.show_file_size = !a.prefs.show_file_size; need_title = true; }
            2 => { a.prefs.show_path = !a.prefs.show_path; need_title = true; }
            3 => { a.prefs.theme = a.prefs.theme.next(); need_frame = true; need_reload_alpha = a.has_alpha; }
            4 => { a.prefs.canvas = a.prefs.canvas.next(); need_reload_alpha = a.has_alpha; }
            5 => { a.prefs.pixel_sharp = !a.prefs.pixel_sharp; }
            6 => { a.prefs.always_on_top = !a.prefs.always_on_top; need_frame = true; }
            7 => { a.prefs.wheel_nav = !a.prefs.wheel_nav; }
            8 => { a.prefs.pin_toolbar = !a.prefs.pin_toolbar; }
            9 => { a.prefs.keep_zoom = !a.prefs.keep_zoom; }
            _ => {}
        }
        a.prefs.save();
    });
    if need_frame { frame::apply(hwnd); }
    if need_title { title(hwnd); }
    if need_reload_alpha { load(hwnd); }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

enum Control<'a> {
    Toggle(bool),
    Badge(&'a str),
}

fn row_spec(p: &Prefs, idx: usize) -> (&'static str, Control<'static>) {
    match idx {
        0 => (tr!("photoview.menu.free_zoom"), Control::Toggle(p.free_zoom)),
        1 => (tr!("photoview.settings.show_file_size"), Control::Toggle(p.show_file_size)),
        2 => (tr!("photoview.settings.show_path"), Control::Toggle(p.show_path)),
        3 => (tr!("photoview.settings.theme"), Control::Badge(match p.theme {
            ThemeMode::Auto => tr!("photoview.settings.theme_auto"),
            ThemeMode::Light => tr!("photoview.settings.theme_light"),
            ThemeMode::Dark => tr!("photoview.settings.theme_dark"),
        })),
        4 => (tr!("photoview.settings.canvas_bg"), Control::Badge(match p.canvas {
            CanvasBg::Theme => tr!("photoview.settings.canvas_theme"),
            CanvasBg::DarkGray => tr!("photoview.settings.canvas_graphite"),
            CanvasBg::Black => tr!("photoview.settings.canvas_black"),
            CanvasBg::Checker => tr!("photoview.settings.canvas_checker"),
        })),
        5 => (tr!("photoview.settings.pixel_sharp"), Control::Toggle(p.pixel_sharp)),
        6 => (tr!("photoview.settings.always_on_top"), Control::Toggle(p.always_on_top)),
        7 => (tr!("photoview.settings.mouse_wheel"), Control::Badge(if p.wheel_nav {
            tr!("photoview.settings.wheel_nav")
        } else {
            tr!("photoview.settings.wheel_zoom")
        })),
        8 => (tr!("photoview.settings.pin_toolbar"), Control::Toggle(p.pin_toolbar)),
        _ => (tr!("photoview.settings.keep_zoom"), Control::Toggle(p.keep_zoom)),
    }
}

unsafe fn draw_round(dc: HDC, r: RECT, radius: i32, fill: u32, border: u32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, border);
        let br = CreateSolidBrush(fill);
        let (op, ob) = (SelectObject(dc, pen as _), SelectObject(dc, br as _));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, op);
        SelectObject(dc, ob);
        DeleteObject(pen as _);
        DeleteObject(br as _);
    }
}

pub(crate) unsafe fn draw(dc: HDC, hwnd: HWND, cw: i32, ch: i32, dpi: i32) {
    if !is_open() { return; }
    let (prefs, pal) = APP.with_borrow(|a| (a.prefs, prefs::effective_theme(&a.prefs).1));
    let top = titlebar::height(hwnd);
    let (pr, _) = panel_rect(cw, ch, top, dpi);
    let s = UI.get();
    unsafe {
        draw_round(dc, pr, sc(12, dpi), pal.bg, pal.line);

        let f_hdr = CreateFontW(-sc(14, dpi), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr());
        let f_row = CreateFontW(-sc(13, dpi), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr());
        let f_badge = CreateFontW(-sc(12, dpi), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(sans_face()).as_ptr());
        SetBkMode(dc, TRANSPARENT as _);

        let hdr_h = sc(HEADER_H_DIP, dpi);
        let old = SelectObject(dc, f_hdr as _);
        SetTextColor(dc, pal.text);
        let mut hr = RECT { left: pr.left + sc(14, dpi), top: pr.top, right: pr.right - sc(14, dpi), bottom: pr.top + hdr_h };
        let hdr_title = tr!("photoview.settings.title");
        DrawTextW(dc, wide(hdr_title).as_ptr(), -1, &mut hr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        let sep = CreateSolidBrush(pal.line);
        FillRect(dc, &RECT { left: pr.left + 1, top: pr.top + hdr_h - 1, right: pr.right - 1, bottom: pr.top + hdr_h }, sep);
        DeleteObject(sep as _);

        let saved = SaveDC(dc);
        IntersectClipRect(dc, pr.left + 2, pr.top + hdr_h, pr.right - 2, pr.bottom - sc(4, dpi));
        let row_h = sc(ROW_H_DIP, dpi);
        for i in 0..ITEM_COUNT {
            let ry = pr.top + hdr_h + i as i32 * row_h - s.scroll;
            if ry + row_h < pr.top + hdr_h || ry > pr.bottom { continue; }
            let rr = RECT { left: pr.left + sc(6, dpi), top: ry + sc(2, dpi), right: pr.right - sc(6, dpi), bottom: ry + row_h - sc(2, dpi) };
            if s.hot == Some(i) {
                draw_round(dc, rr, sc(8, dpi), pal.hover, pal.hover);
            }
            let (label, ctrl) = row_spec(&prefs, i);
            let ctrl_w = match ctrl { Control::Toggle(_) => sc(40, dpi), Control::Badge(_) => sc(86, dpi) };
            SelectObject(dc, f_row as _);
            SetTextColor(dc, pal.text);
            let mut lr = RECT { left: rr.left + sc(8, dpi), top: rr.top, right: rr.right - ctrl_w - sc(12, dpi), bottom: rr.bottom };
            DrawTextW(dc, wide(label).as_ptr(), -1, &mut lr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);

            match ctrl {
                Control::Toggle(on) => {
                    let tw = sc(36, dpi);
                    let th = sc(18, dpi);
                    let tx = rr.right - sc(8, dpi) - tw;
                    let ty = (rr.top + rr.bottom - th) / 2;
                    let tr = RECT { left: tx, top: ty, right: tx + tw, bottom: ty + th };
                    let track = if on { pal.accent } else { mix(pal.bg, pal.text, 0.22) };
                    draw_round(dc, tr, th, track, track);
                    let ks = th - sc(4, dpi);
                    let kx = if on { tr.right - ks - sc(2, dpi) } else { tr.left + sc(2, dpi) };
                    let kr = RECT { left: kx, top: ty + sc(2, dpi), right: kx + ks, bottom: ty + sc(2, dpi) + ks };
                    draw_round(dc, kr, ks, rgb(255, 255, 255), rgb(255, 255, 255));
                }
                Control::Badge(val) => {
                    let bw = sc(84, dpi);
                    let bh = sc(22, dpi);
                    let bx = rr.right - sc(8, dpi) - bw;
                    let by = (rr.top + rr.bottom - bh) / 2;
                    let mut br = RECT { left: bx, top: by, right: bx + bw, bottom: by + bh };
                    draw_round(dc, br, sc(8, dpi), mix(pal.bg, pal.accent, 0.16), pal.line);
                    SelectObject(dc, f_badge as _);
                    SetTextColor(dc, pal.accent);
                    DrawTextW(dc, wide(val).as_ptr(), -1, &mut br, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                }
            }
        }
        RestoreDC(dc, saved);
        SelectObject(dc, old);
        DeleteObject(f_hdr as _);
        DeleteObject(f_row as _);
        DeleteObject(f_badge as _);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_clamps_within_short_or_narrow_windows_and_maps_rows() {
        let (r, scroll) = panel_rect(1280, 800, 32, 96);
        assert_eq!(scroll, 0);
        assert!(r.left >= 0 && r.right <= 1280 && r.top > 32 && r.bottom <= 800);
        assert_eq!(row_at(r, 96, 0, r.left + 20, r.top + HEADER_H_DIP + 5), Some(0));
        assert_eq!(row_at(r, 96, 0, r.left + 20, r.top + 10), None); // header

        let (small, max_s) = panel_rect(360, 260, 32, 96);
        assert!(max_s > 0, "short window must enable scrolling");
        assert!(small.bottom <= 260);
    }
}
