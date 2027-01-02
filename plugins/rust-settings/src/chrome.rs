//! rust-settings: the window's own frame. The page reaches the top edge: the caption buttons are drawn here and answered as
//! Windows' own (snap layouts, the system menu, dragging and double clicks keep working), and the scrollbar is a thin thumb.

use super::*;
use std::cell::{Cell, RefCell};
use winrust_common::{
    chrome::{
        caption_btns::{CaptionButtonKind, CaptionClusterLayout, hit_test_caption},
        nc_frame::{
            NcButtonTracking, handle_nc_activate, handle_nc_calc_size, handle_nc_lbutton_down,
            handle_nc_lbutton_up, handle_nc_mouse_leave, handle_nc_mouse_move,
            should_bypass_custom_chrome, track_nc_mouse_leave,
        },
    },
    style,
    ui_metrics::{PhysPoint, PhysRect, ScaledMetrics, WindowMetricsCache, WindowThemeState},
};

const MIN: (i32, i32) = (680, 440); // the smallest window, logical px

thread_local! {
    static TRACK: Cell<NcButtonTracking> = Cell::new(NcButtonTracking::default());
    static STATE: Cell<WindowThemeState> = Cell::new(WindowThemeState::default());
    static METRICS: RefCell<WindowMetricsCache> = const { RefCell::new(WindowMetricsCache::new()) };
    static THEME_GEN: Cell<u64> = const { Cell::new(1) };
}

pub(super) fn sync_dpi(dpi: u32) {
    let mut s = STATE.get();
    s.dpi = dpi.max(96);
    STATE.set(s);
    METRICS.with_borrow_mut(|m| m.invalidate());
}

pub(super) fn bump_theme_gen() {
    THEME_GEN.set(THEME_GEN.get().wrapping_add(1));
}

fn scaled_metrics(r: &style::ResolvedTheme, state: WindowThemeState) -> ScaledMetrics {
    let tgen = THEME_GEN.get();
    METRICS.with_borrow_mut(|c| *c.get_or_compute(&r.geometry, state, tgen))
}

fn cluster_for(cw: i32, ch: i32, dpi: i32, zoomed: bool, r: &style::ResolvedTheme) -> (ScaledMetrics, CaptionClusterLayout) {
    let mut st = STATE.get();
    st.dpi = dpi.max(96) as u32;
    st.maximized = zoomed;
    STATE.set(st);
    let m = scaled_metrics(r, st);
    let layout = chrome_classic::client_cluster_layout(cw, ch, &m, r, zoomed);
    (m, layout)
}

/// The right end of what may stand beside the caption buttons (device px).
pub(super) fn title_right(cw: i32, dpi: i32) -> i32 {
    let r = style::resolved();
    if r.use_native_window_frame {
        return cw - 10 * dpi / 96;
    }
    let (_, layout) = cluster_for(cw, 200, dpi, STATE.get().maximized, &r);
    (layout.minimize_rect.left - 10 * dpi / 96).max(0)
}

fn within(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

unsafe fn hit(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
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
        APP.with_borrow(|a| hit_at(a, pt.x, pt.y, rc.right, zoomed)) as LRESULT
    }
}

/// What the client point (x, y) is for Windows: a caption button, the top resize edge, the draggable caption or the page.
fn hit_at(a: &App, x: i32, y: i32, cw: i32, zoomed: bool) -> u32 {
    let r = style::resolved();
    let (metrics, layout) = cluster_for(cw, (HEAD * a.dpi / 96).max(64), a.dpi, zoomed, &r);
    let win_rect = PhysRect { left: 0, top: 0, right: cw.max(1), bottom: (HEAD * a.dpi / 96).max(64) };
    let ht = hit_test_caption(PhysPoint { x, y }, win_rect, &metrics, &layout, zoomed);
    if matches!(ht, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) {
        return ht;
    }
    let p = |v: i32| v * a.dpi / 96;
    if !zoomed && y < metrics.resize_hit_border_px.min(p(6)).max(1) {
        return HTTOP;
    }
    let free = if x < p(SIDE) {
        y < p(sidebar::SEARCH.0 - 6) && sidebar::header_at(a.dpi, mini::button_visible(), x, y).is_none()
    } else {
        y < p(HEAD) && !(show_back(a) && within(&back_rect(cw, a.dpi), x, y)) && !(!a.home && a.page == APPS_PAGE && within(&search_rect(cw, a.dpi).0, x, y))
    };
    if free { HTCAPTION } else { HTCLIENT }
}

/// The messages of the frame; None leaves the message to the window procedure.
pub(super) unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let native = style::resolved().use_native_window_frame;
    unsafe {
        match msg {
            WM_NCACTIVATE => {
                let mut st = STATE.get();
                let res = handle_nc_activate(hwnd, wp, &mut st, native);
                STATE.set(st);
                InvalidateRect(hwnd, null(), 0);
                res
            }
            WM_NCCALCSIZE => {
                let dpi = match windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) {
                    0 => APP.with(|a| a.try_borrow().map_or(96, |a| a.dpi.max(96))) as u32,
                    d => d,
                };
                handle_nc_calc_size(hwnd, wp, lp, dpi, native)
            }
            WM_NCHITTEST if !should_bypass_custom_chrome(native) => Some(hit(hwnd, wp, lp)),
            WM_GETMINMAXINFO => {
                let dpi = APP.with(|a| a.try_borrow().map_or(96, |a| a.dpi.max(96)));
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: MIN.0 * dpi / 96, y: MIN.1 * dpi / 96 };
                Some(0)
            }
            WM_NCMOUSEMOVE if !should_bypass_custom_chrome(native) => {
                let mut tr = TRACK.get();
                let changed = handle_nc_mouse_move(wp as u32, &mut tr, native);
                track_nc_mouse_leave(hwnd, &mut tr);
                TRACK.set(tr);
                if changed { InvalidateRect(hwnd, null(), 0); }
                CaptionButtonKind::from_hit_test(wp as u32).map(|_| 0)
            }
            WM_NCMOUSELEAVE if !should_bypass_custom_chrome(native) => {
                let mut tr = TRACK.get();
                if handle_nc_mouse_leave(&mut tr) { InvalidateRect(hwnd, null(), 0); }
                TRACK.set(tr);
                None
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if !should_bypass_custom_chrome(native) => {
                if APP.with_borrow_mut(|a| a.pick.take().is_some()) {
                    InvalidateRect(hwnd, null(), 0);
                }
                let mut tr = TRACK.get();
                let res = handle_nc_lbutton_down(wp as u32, &mut tr, native);
                TRACK.set(tr);
                if res.is_some() { InvalidateRect(hwnd, null(), 0); }
                res
            }
            WM_NCLBUTTONUP if !should_bypass_custom_chrome(native) => {
                let mut tr = TRACK.get();
                let clicked = handle_nc_lbutton_up(wp as u32, &mut tr, native);
                TRACK.set(tr);
                if let Some(kind) = clicked {
                    InvalidateRect(hwnd, null(), 0);
                    let cmd = match kind {
                        CaptionButtonKind::Minimize => SC_MINIMIZE,
                        CaptionButtonKind::Maximize if IsZoomed(hwnd) != 0 => SC_RESTORE,
                        CaptionButtonKind::Maximize => SC_MAXIMIZE,
                        CaptionButtonKind::Close => SC_CLOSE,
                    };
                    PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
                    return Some(0);
                }
                CaptionButtonKind::from_hit_test(wp as u32).map(|_| 0)
            }
            _ => None,
        }
    }
}

/// The caption of the window is the page's own, in every look and after every look switch.
///
/// Windows measures a window that has `WS_CAPTION` with a caption of its own (the `WM_NCCALCSIZE`
/// with wParam 0 that `calc_size` hands to `DefWindowProc`), and the compositor paints that caption
/// in the system accent colour — magenta or purple under many themes — until the program hands it
/// its own colours. Measuring the frame again runs `WM_NCCALCSIZE` through `calc_size`, which takes
/// the caption's place for the page, so the one caption left is the one `paint_buttons` draws.
pub(super) fn own_caption(hwnd: HWND, _t: &Theme) {
    let p = style::resolved().extended_palette;
    winrust_common::style::claim_caption(hwnd, p.titlebar_active_bg.to_colorref().raw(), p.titlebar_active_fg.to_colorref().raw());
    if unsafe { IsWindowVisible(hwnd) != 0 } { winrust_common::style::recompute_frame(hwnd); }
}

pub(super) unsafe fn paint_buttons(mem: HDC, a: &App, _t: &Theme, cw: i32, ch: i32, zoomed: bool, ink: &mut Ink) {
    let r = style::resolved();
    if r.use_native_window_frame {
        return;
    }
    let (_, layout) = cluster_for(cw, ch, a.dpi, zoomed, &r);
    let mut st = STATE.get();
    st.dpi = a.dpi.max(96) as u32;
    st.maximized = zoomed;
    unsafe {
        chrome_classic::paint_classic_chrome(mem, cw, ch, st, &r, &layout, TRACK.get(), ink);
    }
}

// ---- the scroll thumb ----

/// The client height in logical px: one step of Page Up / Page Down.
pub(super) fn page_height(ch: i32, dpi: i32) -> i32 {
    (ch * 96 / dpi.max(1) - HEAD).max(1)
}

/// The thumb (device px) for a view scrolled by `scroll` of `max` (logical px); None when everything fits.
pub(super) fn thumb(scroll: i32, max: i32, cw: i32, ch: i32, dpi: i32) -> Option<RECT> {
    let p = |v: i32| v * dpi / 96;
    let (top, len) = (p(HEAD + 6), ch - p(HEAD + 12));
    if max <= 0 || len <= p(40) {
        return None;
    }
    let page = page_height(ch, dpi);
    let h = ((len as i64 * page as i64 / (page + max) as i64) as i32).max(p(36));
    let y = top + ((len - h) as i64 * scroll.clamp(0, max) as i64 / max as i64) as i32;
    Some(RECT { left: cw - p(9), top: y, right: cw - p(4), bottom: y + h })
}

pub(super) fn thumb_rect(a: &App, cw: i32, ch: i32) -> Option<RECT> {
    thumb(a.scroll, view_max(a, cw, ch), cw, ch, a.dpi)
}

/// Whether (x, y) is on the strip the thumb runs in.
pub(super) fn on_track(a: &App, cw: i32, x: i32, y: i32) -> bool {
    x >= cw - 13 * a.dpi / 96 && y >= HEAD * a.dpi / 96
}

/// A press on the strip: grabs the thumb, or turns a page towards the pointer. False when there is nothing to scroll.
pub(super) fn press_track(a: &mut App, cw: i32, ch: i32, y: i32) -> bool {
    let Some(r) = thumb_rect(a, cw, ch) else { return false };
    if y >= r.top && y < r.bottom {
        a.thumb = Some(y - r.top);
    } else {
        let by = page_height(ch, a.dpi) * if y < r.top { -1 } else { 1 };
        a.scroll = (a.scroll + by).clamp(0, view_max(a, cw, ch));
    }
    true
}

/// The held thumb follows the pointer.
pub(super) fn drag_thumb(a: &mut App, cw: i32, ch: i32, y: i32) {
    let (max, Some(grab)) = (view_max(a, cw, ch), a.thumb) else { return };
    let Some(r) = thumb(0, max, cw, ch, a.dpi) else { return };
    let run = (ch - 12 * a.dpi / 96 - HEAD * a.dpi / 96 - (r.bottom - r.top)).max(1);
    a.scroll = ((y - grab - r.top) as i64 * max as i64 / run as i64).clamp(0, max as i64) as i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(rows: usize, dpi: i32) -> App {
        let mut pages: Vec<Page> = (0..PAGE_KEYS.len()).map(|_| Page { title: String::new(), rows: Vec::new() }).collect();
        pages[0].rows = (0..rows).map(|i| Row::Info(i.to_string(), String::new())).collect();
        App { pages, dpi, ..App::default() }
    }

    #[test]
    fn the_thumb_runs_the_whole_strip_and_a_long_page_is_dragged_to_its_end() {
        for dpi in [96, 120, 144, 192] {
            let (cw, ch) = (1010 * dpi / 96, 720 * dpi / 96);
            assert!(thumb_rect(&app(3, dpi), cw, ch).is_none(), "a page that fits has no thumb");
            for rows in [20, 1500] {
                let mut a = app(rows, dpi);
                let max = view_max(&a, cw, ch);
                let first = thumb_rect(&a, cw, ch).unwrap();
                assert!(first.top >= HEAD * dpi / 96);
                assert!(press_track(&mut a, cw, ch, first.top + 2));
                drag_thumb(&mut a, cw, ch, ch * 2);
                assert_eq!(a.scroll, max);
                assert!(thumb_rect(&a, cw, ch).unwrap().bottom <= ch);
                drag_thumb(&mut a, cw, ch, -50);
                assert_eq!(a.scroll, 0);
            }
        }
    }

    #[test]
    fn a_press_beside_the_thumb_turns_one_page() {
        let mut a = app(100, 96);
        assert!(press_track(&mut a, 1010, 720, 700));
        assert_eq!((a.scroll, a.thumb), (720 - HEAD, None));
        assert!(press_track(&mut a, 1010, 720, HEAD + 7));
        assert_eq!(a.scroll, 0);
    }

    #[test]
    fn the_header_drags_the_window_and_its_controls_do_not() {
        let a = App { home: true, ..app(3, 96) };
        let at = |x, y| hit_at(&a, x, y, 1010, false);
        let r = style::resolved();
        let (_, layout) = cluster_for(1010, (HEAD * a.dpi / 96).max(64), a.dpi, false, &r);
        let cx = |rc: PhysRect| (rc.left + rc.right) / 2;
        let cy = |rc: PhysRect| (rc.top + rc.bottom) / 2;
        assert_eq!((at(SIDE - 38, 44), at(SIDE - 63, 44)), (HTCLIENT, HTCAPTION)); // Mini, then its left gap
        assert_eq!(
            (
                at(cx(layout.close_rect), cy(layout.close_rect)),
                at(cx(layout.maximize_rect), cy(layout.maximize_rect)),
                at(cx(layout.minimize_rect), cy(layout.minimize_rect)),
            ),
            (HTCLOSE, HTMAXBUTTON, HTMINBUTTON)
        );
        assert_eq!((at(500, 2), at(500, 50), at(500, HEAD + 5)), (HTTOP, HTCAPTION, HTCLIENT));
        assert_eq!((at(40, 40), at(SIDE - 8, 40), at(60, 105)), (HTCLIENT, HTCAPTION, HTCLIENT)); // the logo, beside it, the search
        let (_, zlayout) = cluster_for(1010, (HEAD * a.dpi / 96).max(64), a.dpi, true, &r);
        assert_eq!(hit_at(&a, cx(zlayout.maximize_rect), 1, 1010, true), HTMAXBUTTON); // maximized: the top edge belongs to the buttons
    }

    /// One caption only, the page's own. Windows measures a new window with a caption of its own
    /// (`WM_NCCALCSIZE` with wParam 0, the form both chrome modules hand to `DefWindowProc`), so the
    /// page reaches the top edge only once the frame is measured again — and it stays there over a
    /// look switch, which is what keeps two title bars (the compositor's and ours) from stacking.
    #[test]
    fn a_look_switch_keeps_the_single_caption_the_page_draws() {
        use windows_sys::Win32::UI::HiDpi::GetSystemMetricsForDpi;
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe {
                if let Some(r) = message(h, m, w, l) { return r; }
                DefWindowProcW(h, m, w, l)
            }
        }
        unsafe {
            let name = wide("rust-settings-caption-test");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(proc);
            wc.lpszClassName = name.as_ptr();
            assert_ne!(RegisterClassW(&wc), 0);
            let h = CreateWindowExW(0, name.as_ptr(), wide("t").as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 900, 600, null_mut(), null_mut(), null_mut(), null_mut());
            assert!(!h.is_null());
            // How much of the window lies outside the client area: the resize border below it, once
            // the page takes the caption's place.
            let outside = || {
                let (mut w, mut c): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
                GetWindowRect(h, &mut w);
                GetClientRect(h, &mut c);
                (w.bottom - w.top) - (c.bottom - c.top)
            };
            let opened = outside();
            winrust_common::style::recompute_frame(h);
            let framed = outside();
            assert!(framed < opened, "the page must take the caption's place: {opened} px outside it at first, {framed} after measuring");
            let dpi = match GetDpiForWindow(h) as i32 { 0 => 96, d => d };
            let border = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi as u32) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi as u32);
            let top_border = winrust_common::chrome::nc_frame::win10_top_border_px(winrust_common::windows_build());
            assert!(framed <= border.max(8) + top_border, "{framed} px outside the page: a caption strip is left for the compositor");
            frame(h); // a look switch: the theme's attributes, then the measurement made of them
            assert_eq!(outside(), framed);
            ShowWindow(h, SW_SHOWNA);
            frame(h); // and the switch on screen, where the frame is measured again at once
            assert_eq!(outside(), framed);
            DestroyWindow(h);
            UnregisterClassW(name.as_ptr(), null_mut());
        }
    }
}
