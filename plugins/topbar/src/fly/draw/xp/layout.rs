//! Pure physical-pixel geometry for the Windows XP two-column Start menu.

use super::*;

/// Top Luna header bar containing the user avatar and username.
pub(super) fn header_rect(w: i32) -> RECT {
    RECT { left: 0, top: 0, right: sc(w), bottom: sc(HEADER_H) }
}

/// User avatar square inside the top Luna header.
pub(super) fn avatar_rect(_w: i32) -> RECT {
    let pad = sc(6);
    let sz = sc(HEADER_H - 12);
    RECT { left: sc(10), top: pad, right: sc(10) + sz, bottom: pad + sz }
}

/// Bottom Luna footer bar containing Log Off and Turn Off Computer.
pub(super) fn footer_rect(w: i32, h: i32) -> RECT {
    RECT { left: 0, top: sc(h - FOOTER_H), right: sc(w), bottom: sc(h) }
}

/// White left column pane between header and footer.
pub(super) fn left_pane_rect(_w: i32, h: i32) -> RECT {
    RECT { left: sc(2), top: sc(HEADER_H), right: sc(LEFT_W), bottom: sc(h - FOOTER_H) }
}

/// Light-blue right column pane between header and footer.
pub(super) fn right_pane_rect(w: i32, h: i32) -> RECT {
    RECT { left: sc(LEFT_W), top: sc(HEADER_H), right: sc(w - 2), bottom: sc(h - FOOTER_H) }
}

/// Bottom "All Programs ▸" button inside the left column.
pub(crate) fn all_programs_rect(_w: i32, h: i32) -> RECT {
    let bottom = sc(h - FOOTER_H - PAD_Y);
    RECT { left: sc(PAD_X), top: bottom - sc(ALL_PROGS_H), right: sc(LEFT_W - PAD_X), bottom }
}

/// Logical y where the left-column scrollable app list ends (above "All Programs ▸").
pub(super) fn left_list_bottom(h: i32) -> i32 {
    h - FOOTER_H - PAD_Y - ALL_PROGS_H - 6
}

/// Logical y where the left-column scrollable app list begins.
pub(super) fn left_list_top() -> i32 {
    HEADER_H + PAD_Y
}

/// Logical height available for left-column pinned/frequent rows.
pub(crate) fn left_rows_avail(h: i32) -> i32 {
    (left_list_bottom(h) - left_list_top()).max(0)
}

/// Maximum vertical scroll offset in logical px for `rows` items in the left column.
pub(crate) fn left_max_scroll(h: i32, rows: usize) -> i32 {
    (rows as i32 * ROW_H - left_rows_avail(h)).max(0)
}

/// Physical rect for row `i` in the left column scrolled by `sy` logical px.
pub(crate) fn left_row(i: usize, sy: i32) -> RECT {
    let top = sc(left_list_top()) + i as i32 * sc(ROW_H) - sc(sy);
    RECT { left: sc(PAD_X), top, right: sc(LEFT_W - PAD_X), bottom: top + sc(ROW_H) }
}

/// Visible clipped rect of a left-column row, or `None` if scrolled completely out of view.
pub(crate) fn left_row_clip(rc: RECT, h: i32) -> Option<RECT> {
    let top = rc.top.max(sc(left_list_top()));
    let bottom = rc.bottom.min(sc(left_list_bottom(h)));
    (bottom > top).then_some(RECT { top, bottom, ..rc })
}

/// Physical rect for system link `j` in the right column.
pub(crate) fn right_link_rect(j: usize, w: i32) -> RECT {
    let top = sc(HEADER_H + PAD_Y) + j as i32 * sc(LINK_H);
    RECT { left: sc(LEFT_W + PAD_X), top, right: sc(w - PAD_X - 2), bottom: top + sc(LINK_H) }
}

/// Number of right-column system links that fit cleanly above the footer.
pub(crate) fn right_link_count(h: i32, total: usize) -> usize {
    let avail = (h - FOOTER_H - PAD_Y) - (HEADER_H + PAD_Y);
    ((avail / LINK_H.max(1)).max(0) as usize).min(total)
}

/// "Log Off" button rect in the bottom-right footer.
pub(crate) fn logoff_rect(w: i32, h: i32) -> RECT {
    let sd = shutdown_rect(w, h);
    let btn_w = sc(112);
    RECT { left: (sd.left - sc(8) - btn_w).max(sc(8)), top: sd.top, right: sd.left - sc(8), bottom: sd.bottom }
}

/// "Turn Off Computer" button rect in the bottom-right footer.
pub(crate) fn shutdown_rect(w: i32, h: i32) -> RECT {
    let top = sc(h - FOOTER_H + 6);
    let bottom = sc(h - 6);
    let right = sc(w - 10);
    RECT { left: right - sc(136), top, right, bottom }
}

/// Power confirmation (Cancel, Go) buttons replacing the footer buttons while `asks_power()` is active.
pub(crate) fn confirm_rects(w: i32, h: i32) -> (RECT, RECT) {
    let top = sc(h - FOOTER_H + 6);
    let bottom = sc(h - 6);
    let go_r = sc(w - 10);
    let go = RECT { left: go_r - sc(120), top, right: go_r, bottom };
    let cancel = RECT { left: go.left - sc(8) - sc(104), top, right: go.left - sc(8), bottom };
    (cancel, go)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xp_layout_keeps_header_columns_all_programs_and_footer_within_bounds() {
        for h in [XP_MIN_H, 460, XP_MAX_H] {
            let hdr = header_rect(XP_W);
            let ftr = footer_rect(XP_W, h);
            let lp = left_pane_rect(XP_W, h);
            let rp = right_pane_rect(XP_W, h);
            let ap = all_programs_rect(XP_W, h);
            let av = avatar_rect(XP_W);
            let lo = logoff_rect(XP_W, h);
            let sd = shutdown_rect(XP_W, h);

            assert_eq!(hdr.top, 0);
            assert_eq!(lp.top, hdr.bottom);
            assert_eq!(rp.top, hdr.bottom);
            assert_eq!(lp.right, rp.left);
            assert_eq!(lp.bottom, ftr.top);
            assert_eq!(ftr.bottom, sc(h));
            assert!(av.top >= hdr.top && av.bottom <= hdr.bottom);
            assert!(ap.top >= lp.top && ap.bottom <= lp.bottom);
            assert!(lo.right < sd.left && lo.top >= ftr.top && sd.bottom <= ftr.bottom);
            assert!(right_link_count(h, 8) >= 6);
        }
    }
}
