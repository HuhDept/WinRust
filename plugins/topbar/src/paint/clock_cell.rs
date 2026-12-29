//! The horizontal bar's clock cell: time over the date, with the macOS-like hover growth of the "Clock" bit.

use super::*;

pub(crate) unsafe fn paint_clock_cell(dc: HDC, cb: RECT, mid: i32, hot: i32, f_bold: HFONT, f_small: HFONT) {
    glow(dc, CLOCK, hot == CLOCK || fly::is_open(fly::Kind::Cal) && !fly::month_only(), cb, pal().bg, pal().hover, sc(8));
    let (tm, dt) = clock_texts();
    let (kscale, _) = icon_scale(CLOCK, hot == CLOCK, 512); // "Clock" bit in Opt::HoverIcons
    let cb = nudge_rect(cb, kscale, bar_edge());
    SelectObject(dc, f_bold);
    text_scaled(dc, &tm, RECT { left: cb.left, top: cb.top, right: cb.right, bottom: if dt.is_empty() { cb.bottom } else { mid + sc(1) } }, pal().text, DT_CENTER, kscale);
    SelectObject(dc, f_small);
    text_scaled(dc, &dt, RECT { left: cb.left, top: mid - sc(1), right: cb.right, bottom: cb.bottom }, mix(pal().dim, pal().text, 0.35), DT_CENTER, kscale);
}
