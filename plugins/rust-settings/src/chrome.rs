//! rust-settings: the window's own frame. The page reaches the top edge: the caption buttons are drawn here and answered as
//! Windows' own (snap layouts, the system menu, dragging and double clicks keep working), and the scrollbar is a thin thumb.

use super::*;

use winrust_common::ui::chrome::{self as caption, buttons, within};
pub(super) use caption::{page_height, scroll_indicator, thumb, title_right};
pub(crate) const MIN: (i32, i32) = (680, 440);

/// What the client point (x, y) is for Windows: a caption button, the top resize edge, the draggable caption or the page.
fn hit_at(a: &App, x: i32, y: i32, cw: i32, zoomed: bool) -> u32 {
    let p = |v: i32| v * a.dpi / 96;
    if let Some(h) = caption::edge(a.dpi, x, y, cw, zoomed) { return h; }
    let free = if x < p(SIDE) {
        y < p(sidebar::SEARCH.0 - 6)
    } else {
        y < p(HEAD) && !(show_back(a) && within(&back_rect(cw, a.dpi, a.page), x, y)) && !(!a.home && a.page == APPS_PAGE && within(&search_rect(cw, a.dpi).0, x, y))
    };
    if free { HTCAPTION } else { HTCLIENT }
}

/// The messages of the frame; None leaves the message to the window procedure.
pub(super) unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    unsafe {
        if matches!(msg, WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK) && APP.with_borrow_mut(|a| a.pick.take().is_some()) {
            InvalidateRect(hwnd, null(), 0);
        }
        caption::message(hwnd, msg, wp, lp, MIN, |x, y, cw, zoomed| APP.with_borrow(|a| hit_at(a, x, y, cw, zoomed)))
    }
}

pub(super) unsafe fn paint_buttons(hwnd: HWND, mem: HDC, a: &App, t: &Theme, cw: i32, zoomed: bool, ink: &mut Ink) {
    let (hot, held) = caption::button_state(hwnd);
    unsafe {
        glass::with_canvas(mem, |g| {
            for (h, r) in buttons(cw, a.dpi) {
                if hot == h {
                    let k = if held == h { surface::CAPTION_PRESSED } else { 1.0 };
                    if h == HTCLOSE { glass::fill_rounded_on(g, r, surface::CLOSE_HOVER, k, 0) } else { glass::fill_rounded_on(g, r, t.fg, surface::CAPTION_HOVER * k, 0) }
                }
            }
        });
        for (h, r) in buttons(cw, a.dpi) {
            let glyph = caption::glyph(h, zoomed);
            ink.icon(glyph_size::CAPTION, glyph, r, if hot == h && h == HTCLOSE { surface::ON_CLOSE } else { t.fg }, DT_CENTER);
        }
    }
}

pub(super) fn thumb_rect(a: &App, cw: i32, ch: i32) -> Option<RECT> {
    thumb(a.scroll, view_max(a, cw, ch), cw, ch, a.dpi)
}

/// Whether (x, y) is on the strip the thumb runs in.
pub(super) fn on_track(a: &App, cw: i32, x: i32, y: i32) -> bool {
    x >= cw - scrollbar::HIT_WIDTH * a.dpi / 96 && y >= HEAD * a.dpi / 96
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
                let nav = scroll_indicator(SIDE * dpi / 96, 0, ch, dpi);
                assert_eq!(first.right - first.left, nav.right - nav.left);
                assert_eq!(cw - first.right, SIDE * dpi / 96 - nav.right);
                assert!(on_track(&a, cw, first.left - 1, first.top));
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
        assert_eq!((at(SIDE - 38, 44), at(SIDE - 63, 44)), (HTCAPTION, HTCAPTION)); // static title
        assert_eq!((at(1000, 10), at(950, 10), at(900, 10)), (HTCLOSE, HTMAXBUTTON, HTMINBUTTON));
        assert_eq!((at(500, 2), at(500, 50), at(500, HEAD + 5)), (HTTOP, HTCAPTION, HTCLIENT));
        assert_eq!((at(40, 40), at(SIDE - 8, 40), at(60, 65)), (HTCAPTION, HTCAPTION, HTCLIENT)); // the logo, beside it, the search
        assert_eq!(hit_at(&a, 950, 1, 1010, true), HTMAXBUTTON); // maximized: the top edge belongs to the buttons
    }
}
