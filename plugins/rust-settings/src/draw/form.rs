//! Settings forms use one surface per section, with captions and labels on the same grid.
use super::*;

pub(crate) fn grouped(page: usize) -> bool {
    page != APPS_PAGE
}

/// Leading glyphs share a center and label edge, independent of their size or hover treatment.
/// The input rectangle starts at the content margin, in device pixels.
pub(crate) fn icon_label(inner: RECT, p: &dyn Fn(i32) -> i32) -> (RECT, RECT) {
    let icon = RECT { right: inner.left + p(glyph_size::NAV.px() as i32), ..inner };
    let label = RECT { left: inner.left + p(DETAIL_INDENT), ..inner };
    (icon, label)
}

/// Only the paint changes. The full row stays clickable.
pub(crate) fn highlight(r: RECT, page: usize, row: &Row, dpi: i32) -> RECT {
    let y = space::TIGHT * dpi / 96;
    let x = if grouped(page) && !standalone(row) { HIGHLIGHT_X * dpi / 96 } else { y };
    RECT { left: r.left + x, right: r.right - x, top: r.top + y, bottom: r.bottom - y }
}

pub(super) unsafe fn sections(mem: HDC, t: &Theme, view: RECT, rows: &[Row], y: impl Fn(usize) -> i32, dpi: i32) {
    let (left, right) = col(view.right, dpi);
    let rd = if t.square { 0 } else { diameter::GROUP * dpi / 96 };
    let mut start = 0;
    unsafe {
        glass::with_canvas(mem, |g| {
            for end in (0..=rows.len()).filter(|&i| i == rows.len() || standalone(&rows[i])) {
                if end > start && y(end) > view.top && y(start) < view.bottom {
                    let edge = GROUP_EDGE * dpi / 96;
                    let r = RECT { left, right, top: y(start) - edge, bottom: y(end) };
                    glass::fill_rounded_on(g, r, t.group(), 1.0, rd);
                }
                start = end + 1;
            }
        });
    }
}

/// The same rectangle anchors the popup and the field. Short values stay aligned.
pub(crate) fn combo_rect(row: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let right = row.right - p(FORM_PAD);
    let width = p(control::FIELD_MAX).min((row.right - row.left - p(2 * FORM_PAD)) / 2);
    let top = (row.top + row.bottom - p(FIELD_H)) / 2;
    RECT { left: right - width, right, top, bottom: top + p(FIELD_H) }
}

#[test]
fn combo_has_consistent_margins_and_room_for_label_and_arrow() {
    for dpi in [96, 120, 144, 168, 192] {
        let p = |x| x * dpi / 96;
        for w in [680, 960, 1010, 1600] {
            let (left, right) = col(p(w), dpi);
            let r = combo_rect(RECT { left, right, top: 0, bottom: p(ROW_H) }, dpi);
            assert_eq!(r.right, right - p(FORM_PAD));
            assert_eq!(r.bottom - r.top, p(FIELD_H));
            assert!((r.top + p(GROUP_EDGE) - p(FORM_PAD)).abs() <= 1);
            assert!((p(ROW_H) - r.bottom + p(GROUP_EDGE) - p(FORM_PAD)).abs() <= 1);
            assert!(r.left - left >= p(150) && r.right - r.left >= p(160));
        }
    }
}

#[test]
fn highlight_matches_outer_padding_at_each_scale() {
    let row = Row::Info(String::new(), String::new());
    for dpi in [96, 106, 120, 144, 168, 192, 240] {
        let p = |v| v * dpi / 96;
        let r = RECT { left: p(290), right: p(730), top: p(112), bottom: p(112 + ROW_H) };
        let h = highlight(r, MENU_PAGE, &row, dpi);
        let margin = h.left - r.left;
        assert_eq!(margin, r.right - h.right);
        assert!((margin - (p(GROUP_EDGE) + h.top - r.top)).abs() <= 1);
        assert!(margin < p(FORM_PAD));
        if dpi == 144 { assert_eq!(margin, 18); }
        assert_eq!(highlight(r, 0, &row, dpi).left, h.left);
        assert_eq!(highlight(r, APPS_PAGE, &row, dpi).left, r.left + p(space::TIGHT));
    }
}
