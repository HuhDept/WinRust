//! Integrated Windows 11 title bar caption buttons (-, [], x), layout reservation,
//! DWM 1 px top frame extension, and chrome hit-test pass-through.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows_sys::Win32::UI::Controls::MARGINS;

pub(crate) const CAP_MIN: i32 = 21; // integrated titlebar minimize button
pub(crate) const CAP_MAX: i32 = 22; // integrated titlebar maximize / restore button
pub(crate) const CAP_CLOSE: i32 = 23; // integrated titlebar close button
pub(crate) const CAP_BTN_W: i32 = 46; // standard Windows 11 caption button width (DIP)
pub(crate) const TAB_BAR_H: i32 = 36; // height of the merged tab / title bar row (DIP)

thread_local! { static CAP_DOWN: Cell<i32> = const { Cell::new(NONE) }; }

/// Extends the DWM frame 1 px into the top of the client area so a `WM_NCCALCSIZE` borderless
/// `RustExplorer` window keeps native Windows 11 rounded corners and drop shadow.
pub fn extend_titlebar_frame(h: HWND) {
    unsafe {
        let m = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
        DwmExtendFrameIntoClientArea(h, &m);
    }
}

/// Computes integrated Windows 11 caption button rects (`min`, `max`, `close`) and the remaining
/// horizontal width available for the tab strip so tabs, `+`, and caption buttons stay strictly disjoint
/// across all window widths and DPIs.
pub(crate) fn caption_layout(cw: i32) -> (RECT, RECT, RECT, i32) {
    let empty = rc(0, 0, 0, 0);
    if cw <= 0 { return (empty, empty, empty, 0); }
    let (cbw, cbh, gap) = (sc(CAP_BTN_W), sc(34), sc(6));
    let min_tabs = sc(40);
    if cw >= min_tabs + cbw * 3 + gap {
        let cap_close = rc(cw - cbw, 0, cw, cbh);
        let cap_max = rc(cap_close.left - cbw, 0, cap_close.left, cbh);
        let cap_min = rc(cap_max.left - cbw, 0, cap_max.left, cbh);
        return (cap_min, cap_max, cap_close, cap_min.left - gap);
    }
    if cw >= min_tabs + cbw + gap {
        let cap_close = rc(cw - cbw, 0, cw, cbh);
        return (empty, empty, cap_close, cap_close.left - gap);
    }
    (empty, empty, empty, cw)
}

pub(crate) fn tab_strip_width(cw: i32) -> i32 {
    caption_layout(cw).3
}

/// Passes top resize edge and empty tab/titlebar space through `RxChrome` to `RustExplorer`
/// so Windows handles native drag-to-move, Aero Snap, double-click maximize/restore, and system menu.
pub(crate) unsafe fn chrome_nchittest(h: HWND, sx: i32, sy: i32, layout_now: impl FnOnce() -> Layout) -> LRESULT {
    let mut pt = POINT { x: sx, y: sy };
    ScreenToClient(h, &mut pt);
    let root = GetParent(h);
    let zoomed = !root.is_null() && IsZoomed(root) != 0;
    if !zoomed && pt.y < sc(4).max(4) {
        return HTTRANSPARENT as isize;
    }
    if pt.y < sc(TAB_BAR_H) {
        let l = layout_now();
        if hit(&l, pt.x, pt.y) == NONE {
            return HTTRANSPARENT as isize;
        }
    }
    HTCLIENT as isize
}

pub(crate) unsafe fn caption_press(h: HWND, m: u32, k: i32) -> bool {
    if !matches!(k, CAP_MIN | CAP_MAX | CAP_CLOSE) { return false; }
    if m == WM_LBUTTONDOWN {
        CAP_DOWN.set(k);
        PRESS.set((k, now()));
        SetCapture(h);
        InvalidateRect(h, ptr::null(), 0);
    }
    true
}

pub(crate) unsafe fn caption_release(h: HWND, x: i32, y: i32, layout_now: impl FnOnce() -> Layout) -> bool {
    let cap = CAP_DOWN.replace(NONE);
    if cap == NONE { return false; }
    if GetCapture() == h { ReleaseCapture(); }
    let l = layout_now();
    HOT.set(NONE);
    InvalidateRect(h, ptr::null(), 0);
    if hit(&l, x, y) == cap {
        let root = GetParent(h);
        match cap {
            CAP_MIN => { ShowWindow(root, SW_MINIMIZE); }
            CAP_MAX => { ShowWindow(root, if IsZoomed(root) != 0 { SW_RESTORE } else { SW_MAXIMIZE }); }
            CAP_CLOSE => { PostMessageW(root, WM_CLOSE, 0, 0); }
            _ => {}
        }
    }
    true
}

pub(crate) fn caption_cancel() {
    CAP_DOWN.set(NONE);
}

/// Paints the integrated Windows 11 caption buttons (-, [], x) flush top-right on the tab strip.
pub(crate) unsafe fn paint_caption_buttons(dc: HDC, hwnd: HWND, l: &Layout, hot: i32) {
    let parent = GetParent(hwnd);
    let zoomed = !parent.is_null() && IsZoomed(parent) != 0;
    let active_win = !parent.is_null() && GetForegroundWindow() == parent;
    let cap_fg = if active_win { pal().text } else { pal().dim };
    let f_cap = kept_font(10, 400, winrust_common::style::icon_face()) as HFONT;
    SelectObject(dc, f_cap);
    for (k, r, g) in [
        (CAP_MIN, l.cap_min, "\u{E921}"),
        (CAP_MAX, l.cap_max, if zoomed { "\u{E923}" } else { "\u{E922}" }),
        (CAP_CLOSE, l.cap_close, "\u{E8BB}"),
    ] {
        if r.right <= r.left { continue; }
        let is_hot = hot == k;
        if k == CAP_CLOSE {
            let t = hv(k, is_hot);
            if t > 0.01 {
                fill(dc, r, mix(pal().bg, winrust_common::style::rgb(196, 43, 28), t), 0);
            }
            text(dc, g, r, if t > 0.45 { winrust_common::style::rgb(255, 255, 255) } else if is_hot { pal().text } else { cap_fg }, DT_CENTER);
        } else {
            glow(dc, k, r, pal().bg, pal().hover, 0, is_hot);
            text(dc, g, r, if is_hot { pal().text } else { cap_fg }, DT_CENTER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_layout_degrades_cleanly_at_narrow_widths() {
        set_dpi(96);
        let (min, max, close, sw) = caption_layout(800);
        assert_eq!((close.left, close.right), (754, 800));
        assert_eq!((max.left, max.right), (708, 754));
        assert_eq!((min.left, min.right), (662, 708));
        assert_eq!(sw, 656);

        let (min, max, close, sw) = caption_layout(120);
        assert_eq!((min.right, max.right), (0, 0));
        assert_eq!((close.left, close.right, sw), (74, 120, 68));

        let (min, max, close, sw) = caption_layout(60);
        assert_eq!((min.right, max.right, close.right, sw), (0, 0, 0, 60));
    }
}
