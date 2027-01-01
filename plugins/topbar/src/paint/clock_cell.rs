//! The horizontal bar's clock cell.

use super::*;

pub(crate) unsafe fn paint_clock_cell(dc: HDC, cb: RECT, mid: i32, hot: i32, f_bold: HFONT, f_small: HFONT) {
    glow(dc, CLOCK, hot == CLOCK || fly::is_open(fly::Kind::Cal) && !fly::month_only(), cb, pal().bg, pal().hover, sc(8));
    let (tm, dt) = clock_texts();
    SelectObject(dc, f_bold);
    text(dc, &tm, RECT { left: cb.left, top: cb.top, right: cb.right, bottom: if dt.is_empty() { cb.bottom } else { mid + sc(1) } }, pal().text, DT_CENTER);
    SelectObject(dc, f_small);
    text(dc, &dt, RECT { left: cb.left, top: mid - sc(1), right: cb.right, bottom: cb.bottom }, mix(pal().dim, pal().text, 0.35), DT_CENTER);
}
