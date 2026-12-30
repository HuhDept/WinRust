//! Opt-in large 24-hour clock on standard vertical side bars: hours above minutes, no date or seconds.
//!
//! Shares the normal side clock's rect and hit area; the only thing that changes is the height reserved for the clock
//! and what is painted inside it.

use super::*;
use super::side_clock::{FontKey, cached_font, font_key};

/// Logical font height of each stacked line at 100% text size.
pub(crate) const BIG_LINE_LOGICAL_PX: i32 = 56;

#[derive(PartialEq)]
struct BigFitKey {
    font: FontKey,
    lines: [String; 2],
    avail_w: i32,
    avail_h: i32,
    base_px: i32,
    min_px: i32,
}

thread_local! {
    // Resolved font size per base font, actual time digits, rect and text size.
    static BIG_FITS: RefCell<Vec<(BigFitKey, Option<i32>)>> = const { RefCell::new(Vec::new()) };
}

/// Only standard left/right bars use the big clock; horizontal and Caelestia keep their normal look.
pub(crate) fn big_side_clock_enabled(on: bool, vertical: bool, caelestia: bool) -> bool {
    on && vertical && !caelestia
}

/// Whether the large stacked side clock is on for the supported standard vertical bars.
pub(crate) fn big_side_clock() -> bool {
    big_side_clock_enabled(opt(Opt::BigSideClock) != 0, vert(), winrust_common::style::caelestia())
}

/// Logical height of one large clock line, growing with the text size setting.
pub(crate) fn big_line_px(font_pct: i32) -> i32 {
    BIG_LINE_LOGICAL_PX * font_pct.max(100) / 100
}

/// Height of the two stacked lines plus a little air, in logical px.
pub(crate) fn big_clock_height(font_pct: i32) -> i32 {
    2 * big_line_px(font_pct) + 8
}

/// Largest pixel height at which both measured lines fit `avail_w` x `avail_h / 2`, or `None` if `min_px` does not fit.
pub(crate) fn big_clock_px(base_px: i32, min_px: i32, avail_w: i32, avail_h: i32, lines: [&str; 2], measure: impl Fn(i32, &str) -> (i32, i32)) -> Option<i32> {
    let max_px = base_px.min(avail_h / 2);
    if avail_h / 2 < min_px || avail_w <= 0 { return None; }
    (min_px..=max_px).rev().find(|&px| lines.iter().all(|s| {
        let (w, h) = measure(px, s);
        w <= avail_w && h <= avail_h / 2
    }))
}

/// The two lines to paint, taken straight from `display_now`'s 24-hour fields.
pub(crate) fn big_clock_lines(t: &SYSTEMTIME) -> (String, String) {
    (format!("{:02}", t.wHour), format!("{:02}", t.wMinute))
}

/// Paints the large stacked clock inside `cb`; returns `false` when the bar is too small, so the normal clock can take over.
pub(super) unsafe fn paint_big_clock(dc: HDC, cb: RECT, base_font: HFONT) -> bool {
    let (avail_w, avail_h) = ((cb.right - cb.left).max(1), (cb.bottom - cb.top).max(1));
    let pct = match opt(Opt::FontPct) { 0 => 100, p => p as i32 };
    let base_px = sc(big_line_px(pct));
    let min_px = sc(14).max(8);
    let Some(base_key) = font_key(base_font) else { return false; };
    let (hours, minutes) = big_clock_lines(&display_now());
    let key = BigFitKey { font: base_key, lines: [hours.clone(), minutes.clone()], avail_w, avail_h, base_px, min_px };
    let prev = GetCurrentObject(dc, OBJ_FONT as u32);
    let px = BIG_FITS.with_borrow_mut(|cache| {
        if let Some(p) = cache.iter().find(|(k, _)| *k == key).map(|(_, p)| *p) { return p; }
        let p = big_clock_px(base_px, min_px, avail_w, avail_h, [hours.as_str(), minutes.as_str()], |px, s| text_size(dc, cached_font(base_font, base_key, px), s));
        if cache.len() >= 12 { cache.remove(0); }
        cache.push((key, p));
        p
    });
    let Some(px) = px else { SelectObject(dc, prev); return false; };
    let f = cached_font(base_font, base_key, px);
    let mid = (cb.top + cb.bottom) / 2;
    SelectObject(dc, f);
    text(dc, &hours, RECT { left: cb.left, top: cb.top, right: cb.right, bottom: mid }, pal().text, DT_CENTER);
    text(dc, &minutes, RECT { left: cb.left, top: mid, right: cb.right, bottom: cb.bottom }, pal().text, DT_CENTER);
    SelectObject(dc, prev);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::side_clock::{NARROW_PAD_X, side_clock_rect};

    #[test]
    fn big_clock_lines_use_the_display_now_hour_and_minute_directly() {
        let mut t = SYSTEMTIME::default();
        t.wHour = 9; t.wMinute = 5; t.wSecond = 59;
        assert_eq!(big_clock_lines(&t), ("09".into(), "05".into()));
        t.wHour = 23; t.wMinute = 59; t.wSecond = 0;
        assert_eq!(big_clock_lines(&t), ("23".into(), "59".into()));
    }

    #[test]
    fn big_side_clock_is_off_by_default_and_only_on_standard_vertical_bars() {
        assert!(!big_side_clock_enabled(false, true, false));
        assert!(!big_side_clock_enabled(true, false, false));
        assert!(!big_side_clock_enabled(true, true, true));
        assert!(big_side_clock_enabled(true, true, false));
    }

    #[test]
    fn big_clock_height_and_font_px_respect_measured_width_height_and_text_size() {
        assert_eq!(big_line_px(100), 56);
        assert_eq!(big_clock_height(100), 120);
        assert_eq!(big_clock_height(150), 176);
        let measure = |px: i32, s: &str| (s.len() as i32 * px * 11 / 20, (px * 12 + 9) / 10);
        assert_eq!(big_clock_px(56, 14, 56, 120, ["09", "05"], measure), Some(50));
        assert_eq!(big_clock_px(56, 14, 40, 120, ["23", "59"], measure), Some(37));
        assert_eq!(big_clock_px(56, 14, 40, 60, ["23", "59"], measure), Some(25));
        assert_eq!(big_clock_px(56, 14, 12, 120, ["09", "05"], measure), None);
        assert_eq!(big_clock_px(56, 14, 40, 20, ["09", "05"], measure), None);
    }

    #[test]
    fn dwrite_big_clock_measures_actual_digits_on_narrow_and_wide_side_bars_at_every_dpi() {
        let old = SCALE.get();
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let f_bold = bar_fonts()[3];
            let base_key = font_key(f_bold).unwrap();
            let pct = match opt(Opt::FontPct) { 0 => 100, p => p as i32 };
            let (hours, minutes) = big_clock_lines(&display_now());
            let lines = [hours.as_str(), minutes.as_str()];
            let measure = |px: i32, s: &str| text_size(dc, cached_font(f_bold, base_key, px), s);
            for scale in [1.0f32, 1.25, 1.5, 2.0] {
                SCALE.set(scale);
                for bar_w in [44, 48, 60, 68, 220] {
                    let r = side_clock_rect(sc(bar_w), 0, sc(big_clock_height(pct)), false, sc(NARROW_PAD_X), sc(6));
                    assert!(paint_big_clock(dc, r, f_bold), "scale={scale} bar={bar_w}: big clock should fit");
                    let (avail_w, avail_h) = (r.right - r.left, r.bottom - r.top);
                    let px = big_clock_px(sc(big_line_px(pct)), sc(14).max(8), avail_w, avail_h, lines, measure).unwrap();
                    let f = cached_font(f_bold, base_key, px);
                    for s in lines {
                        let (w, h) = text_size(dc, f, s);
                        assert!(w <= avail_w && h <= avail_h / 2, "scale={scale} bar={bar_w}: {s} at {px}px measures {w}x{h} for {avail_w}x{}", avail_h / 2);
                    }
                    assert!(px > base_key.0, "scale={scale} bar={bar_w}: {px} no larger than the normal bar font {}", base_key.0);
                }
            }
            // too narrow or too short: let the normal clock take over instead of clipping
            let tiny = RECT { left: 0, top: 0, right: 8, bottom: sc(big_clock_height(pct)) };
            assert!(!paint_big_clock(dc, tiny, f_bold));
            let flat = RECT { left: 0, top: 0, right: sc(60), bottom: sc(10) };
            assert!(!paint_big_clock(dc, flat, f_bold));
            DeleteDC(dc);
        }
        SCALE.set(old);
    }
}
