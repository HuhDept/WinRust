//! The Windows 11 Explorer frame while the native look is on: the tabs share the top strip with the caption buttons,
//! which are painted by the chrome window and answered as Windows' own (snap layouts, the system menu, dragging and
//! double clicks keep working). The window keeps WS_OVERLAPPEDWINDOW; WM_NCCALCSIZE gives the caption's place to the
//! client area and WM_NCHITTEST tells Windows which parts of the strip are caption.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::cell::Cell;
use winrust_common::style::rgb;
use winrust_common::ui::chrome;

thread_local! { static FRAMED: Cell<Option<bool>> = const { Cell::new(None) }; }

pub(crate) fn dpi() -> i32 { sc(96).max(96) }

/// Width the caption buttons take at the right end of the tab strip (device px), plus a small gap.
pub(crate) fn caption_reserve(cw: i32) -> i32 {
    let left = chrome::buttons(cw, dpi()).into_iter().map(|(_, r)| r.left).min().unwrap_or(cw);
    (cw - left).max(0) + sc(4)
}

/// What the client point (x, y) is for Windows: a caption button, the top resize edge, the draggable tab strip or the page.
fn hit_at(x: i32, y: i32, cw: i32, zoomed: bool) -> u32 {
    if let Some(edge) = chrome::edge(dpi(), x, y, cw, zoomed) { return edge; }
    if y < sc(win11::ROW_H) {
        let n = ST.with(|s| s.try_borrow().map_or(1, |s| s.tabs.len()));
        let l = layout(cw, n);
        let on_control = l.tabs.iter().any(|t| inside(t, x, y)) || inside(&l.plus, x, y) || inside(&l.tabs_prev, x, y) || inside(&l.tabs_next, x, y);
        return if on_control { HTCLIENT } else { HTCAPTION };
    }
    HTCLIENT
}

fn hit_plain(_x: i32, _y: i32, _cw: i32, _zoomed: bool) -> u32 { HTCLIENT }

/// The frame messages; None leaves the message to the window procedure. `h` is the top-level window.
pub(crate) unsafe fn message(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    // fullscreen (F11) drops WS_CAPTION: then the client is the whole screen and there are no caption buttons to serve
    let full = (GetWindowLongW(h, GWL_STYLE) as u32) & WS_CAPTION == 0;
    let at: fn(i32, i32, i32, bool) -> u32 = if full { hit_plain } else { hit_at };
    // Windows 11's minimum window: small enough for a narrow screen, large enough for the three-row chrome and a list
    let res = unsafe { chrome::message(h, m, wp, lp, (640, 420), at) };
    if res.is_some() && matches!(m, WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE) {
        // the caption buttons are painted by the chrome child, not by the frame itself
        let tab = ST.with(|s| s.try_borrow().map_or(ptr::null_mut(), |s| s.tab));
        if !tab.is_null() { InvalidateRect(tab, ptr::null(), 0); }
    }
    res
}

/// Recomputes the window frame after the look changed (or the window was just created): the client area takes the
/// caption's place in the native look and gives it back in the WinRust styles.
pub(crate) unsafe fn attach(h: HWND) {
    let want = win11::active();
    FRAMED.with(|f| {
        if f.replace(Some(want)) == Some(want) { return; }
        SetWindowPos(h, ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    });
}

/// The caption buttons at the right end of the tab strip, as stock Windows 11 Explorer draws them.
pub(crate) unsafe fn caption(dc: HDC, chrome_hwnd: HWND, cw: i32) {
    let top = GetAncestor(chrome_hwnd, GA_ROOT);
    if top.is_null() || (GetWindowLongW(top, GWL_STYLE) as u32) & WS_CAPTION == 0 { return; }
    let (hot, held) = chrome::button_state(top);
    let zoomed = IsZoomed(top) != 0;
    let t = win11::tok();
    let red = rgb(0xC4, 0x2B, 0x1C);
    let f = kept_font(10, 400, winrust_common::style::icon_face()) as HFONT;
    let of = SelectObject(dc, f);
    for (code, r) in chrome::buttons(cw, dpi()) {
        let mut ink = pal().text;
        if hot == code {
            let k = if held == code { 0.6 } else { 1.0 };
            if code == HTCLOSE {
                fill(dc, r, mix(t.strip, red, k), 0);
                ink = rgb(0xFF, 0xFF, 0xFF);
            } else {
                fill(dc, r, mix(t.strip, pal().text, 0.07 * k), 0);
            }
        }
        text(dc, chrome::glyph(code, zoomed), r, ink, DT_CENTER);
    }
    SelectObject(dc, of);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_strip_ends_before_the_caption_buttons() {
        // three 46 px caption buttons and a small gap at 96 DPI
        let r = caption_reserve(1000);
        assert!((138..=150).contains(&r), "{r}");
        assert!(r < 1000 / 4);
        assert!(caption_reserve(320) <= 320);
    }
}
