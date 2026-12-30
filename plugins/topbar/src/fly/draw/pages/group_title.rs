//! The title of an open group: its name, or the field to rename it with its selection and caret.
use super::*;
use super::start_tiles::accent_argb;

/// Draws it in `title_rc`, on a ground of the colour `card`.
pub(in crate::fly::draw) unsafe fn group_title(dc: HDC, title_rc: RECT, gname: &str, card: u32, f_title: HFONT) {
    let rename = GROUP_RENAME.with_borrow(|r| r.clone());
    let glass = crate::mac();
    if let Some(ren) = rename {
        if glass {
            crate::mac::glass_pill(dc, title_rc, 1.0);
        } else {
            tint(dc, title_rc, card, mix(card, pal().text, 0.06), sc(8));
            let line_h = sc(2).max(2);
            let us = SaveDC(dc);
            IntersectClipRect(dc, title_rc.left, title_rc.bottom - line_h, title_rc.right, title_rc.bottom);
            fill(dc, title_rc, pal().accent, sc(8));
            RestoreDC(dc, us);
        }
        SelectObject(dc, f_title);
        let inner = RECT { left: title_rc.left + sc(10), right: title_rc.right - sc(10), ..title_rc };
        let mut full_rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if !ren.buf.is_empty() {
            DrawTextW(dc, wide(&ren.buf).as_ptr(), -1, &mut full_rc, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        }
        let tx = ((inner.left + inner.right - full_rc.right) / 2).max(inner.left);
        let (lo, hi) = ren.sel_range();
        if lo < hi {
            let measure = |ci: usize| -> i32 {
                if ci == 0 {
                    return 0;
                }
                let b = char_byte_idx(&ren.buf, ci);
                let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                DrawTextW(dc, wide(&ren.buf[..b]).as_ptr(), -1, &mut rc, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
                rc.right
            };
            let (x0, x1) = ((tx + measure(lo)).max(inner.left), (tx + measure(hi)).min(inner.right));
            fill_alpha(dc, RECT { left: x0 - sc(1), top: title_rc.top + sc(4), right: x1 + sc(1), bottom: title_rc.bottom - sc(5) }, if glass { 0x5A00_0000 | if style().light() { 0 } else { 0xFF_FFFF } } else { accent_argb(0x48) }, sc(5));
        }
        text(dc, &ren.buf, RECT { left: tx, right: inner.right, ..title_rc }, pal().text, DT_LEFT);
        if lo == hi && CARET_ON.get() {
            let b = char_byte_idx(&ren.buf, ren.cursor.min(ren.buf.chars().count()));
            let mut pre_rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if b > 0 {
                DrawTextW(dc, wide(&ren.buf[..b]).as_ptr(), -1, &mut pre_rc, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            }
            let caret_x = (tx + pre_rc.right).min(inner.right - sc(2));
            fill(dc, RECT { left: caret_x, top: title_rc.top + sc(6), right: caret_x + sc(2).max(1), bottom: title_rc.bottom - sc(6) }, pal().accent, 0);
        }
    } else {
        SelectObject(dc, f_title);
        if glass {
            // the name on a piece of glass of its own, as wide as it needs
            let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            DrawTextW(dc, wide(gname).as_ptr(), -1, &mut rc, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            let half = (rc.right / 2 + sc(18)).min((title_rc.right - title_rc.left) / 2);
            let mid = (title_rc.left + title_rc.right) / 2;
            crate::mac::glass_pill(dc, RECT { left: mid - half, right: mid + half, top: title_rc.top + sc(2), bottom: title_rc.bottom - sc(2) }, 0.0);
        }
        text(dc, gname, title_rc, pal().text, DT_CENTER);
    }
}
