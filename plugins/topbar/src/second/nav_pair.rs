//! Secondary vertical bar 2-button navigation row (`[Start, Search]`) layout and hit testing.

use crate::*;
use crate::second::{bar_side_titles, search};

/// Side-by-side rectangles for a 2-button navigation row (`[Start, Search]`) on a secondary vertical bar.
#[allow(clippy::too_many_arguments)]
pub(in crate::second) fn pair_rects(
    bar_w: i32, top: i32, bh: i32, pad: i32, nav_px: i32, min_h: i32,
    compact_min_w: i32, auto_min_w: i32, auto_pad_w: i32, gap_x_wide: i32, gap_x_tight: i32, mode: SideNavMode,
) -> Option<[RECT; 2]> {
    let avail = bar_w - 2 * pad;
    let (_, min_w, gap_x) = crate::buttons::row_capacity(avail, nav_px, compact_min_w, auto_min_w, auto_pad_w, gap_x_wide, gap_x_tight, mode)?;
    let max_w = (bh.max(min_w) * 5 / 4).max(min_w);
    let cell_w = ((avail - gap_x) / 2).clamp(min_w, max_w);
    let cell_h = bh.min((cell_w * 5 / 4).max(min_h));
    let row_w = 2 * cell_w + gap_x;
    let left = pad + (avail - row_w) / 2;
    let y = top + (bh - cell_h) / 2;
    Some([
        RECT { left, top: y, right: left + cell_w, bottom: y + cell_h },
        RECT { left: left + cell_w + gap_x, top: y, right: left + row_w, bottom: y + cell_h },
    ])
}

pub(in crate::second) fn side_pair_rects(bar_w: i32, top: i32, bh: i32) -> Option<[RECT; 2]> {
    if winrust_common::style::caelestia() || bar_w <= 0 {
        return None;
    }
    pair_rects(bar_w, top, bh, sc(GEAR_X.0), crate::buttons::live_nav_px(), sc(16), sc(24), sc(34), sc(6), sc(4), sc(2), side_nav_mode())
}

/// Vertical secondary bar slot positions `(y, h)`, packing `[Start, Search]` into one row when enabled and wide enough.
pub(in crate::second) unsafe fn vertical_slots(w: HWND, width: i32, list: &[usize], side: i32) -> Vec<(i32, i32)> {
    let mut cr = RECT::default();
    GetClientRect(w, &mut cr);
    let d = [-6, 0, 8, -12][i18n::style::bar_size() as usize % 4];
    let bar_w = if cr.right > 0 { cr.right } else { sc(fit::side_width(d, bar_side_titles(w))) };
    let pair = list.len() >= 2 && list.get(2) != Some(&search::SEARCH_SLOT)
        && matches!((list[0], list[1]), (0, search::SEARCH_SLOT) | (search::SEARCH_SLOT, 0))
        && side_pair_rects(bar_w, 0, sc(16)).is_some();
    let rows = list.len() - usize::from(pair);
    let gap = bar_gap();
    let inset = sc(GEAR_X.0);
    let mut out = if bar_side_titles(w) {
        let room = (width - side - sc(8) - inset).max(1);
        let n = rows as i32;
        let bh = fit::side_cell(n, room, gap, icon_px(), icon_air(), sc(16));
        let pair_h = if pair { side_pair_rects(bar_w, 0, bh).map_or(bh, |r| (r[0].bottom - r[0].top).clamp(1, bh)) } else { bh };
        let used = pair_h + (n - 1) * (bh + gap);
        let top = if i18n::style::align_left() { inset } else { ((width - used) / 2).min(inset + room - used).max(inset) };
        (0..n).map(|i| if i == 0 { (top, pair_h) } else { (top + pair_h + gap + (i - 1) * (bh + gap), bh) }).collect()
    } else {
        let mut v = fit::side_slots(width, rows, side, gap, icon_px(), icon_air(), sc(16), i18n::style::align_left());
        if pair && let Some(&(y0, bh)) = v.first()
            && let Some(pr) = side_pair_rects(bar_w, 0, bh)
        {
            let pair_h = (pr[0].bottom - pr[0].top).max(1);
            if pair_h < bh {
                let room = (width - side - sc(8) - inset).max(1);
                let used = pair_h + (rows as i32 - 1) * (bh + gap);
                let top = if i18n::style::align_left() { y0 } else { ((width - used) / 2).min(inset + room - used).max(inset) };
                v = (0..rows as i32).map(|i| if i == 0 { (top, pair_h) } else { (top + pair_h + gap + (i - 1) * (bh + gap), bh) }).collect();
            }
        }
        v
    };
    if pair && let Some(&first) = out.first() { out.insert(0, first); }
    out
}

/// Side-by-side `[Start, Search]` rectangles on a vertical secondary bar when packed into one row.
pub(in crate::second) fn nav_pair_with(list: &[usize], slots: &[(i32, i32)], rects: Option<[RECT; 2]>) -> Option<([usize; 2], [RECT; 2])> {
    if list.len() < 2 || slots.len() < 2 || slots[0] != slots[1] || list.get(2) == Some(&search::SEARCH_SLOT) { return None; }
    if !matches!((list[0], list[1]), (0, search::SEARCH_SLOT) | (search::SEARCH_SLOT, 0)) { return None; }
    Some(([list[0], list[1]], rects?))
}

pub(in crate::second) fn nav_pair(cr: RECT, list: &[usize], slots: &[(i32, i32)]) -> Option<([usize; 2], [RECT; 2])> {
    let rects = slots.first().and_then(|&(y, bh)| side_pair_rects(cr.right, y, bh));
    nav_pair_with(list, slots, rects)
}

pub(in crate::second) fn nav_pair_hit_with(list: &[usize], slots: &[(i32, i32)], rects: Option<[RECT; 2]>, x: i32, y: i32) -> Option<i32> {
    let (keys, rects) = nav_pair_with(list, slots, rects)?;
    if y < slots[0].0 || y >= slots[0].0 + slots[0].1 { return None; }
    Some(keys.into_iter().zip(rects).find_map(|(k, r)| (x >= r.left && x < r.right && y >= r.top && y < r.bottom).then_some(k as i32)).unwrap_or(NONE))
}

pub(in crate::second) fn nav_pair_hit(cr: RECT, list: &[usize], slots: &[(i32, i32)], x: i32, y: i32) -> Option<i32> {
    let rects = slots.first().and_then(|&(sy, bh)| side_pair_rects(cr.right, sy, bh));
    nav_pair_hit_with(list, slots, rects, x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secondary_pair_packs_start_and_search_side_by_side_by_mode() {
        let wide = pair_rects(220, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Auto).unwrap();
        assert_eq!(wide[0].top, wide[1].top);
        assert!(wide[0].left >= 6 && wide[0].right < wide[1].left && wide[1].right <= 214);
        assert!(pair_rects(60, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Auto).is_none());
        let compact = pair_rects(60, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Always).unwrap();
        assert!(compact[0].left >= 6 && compact[0].right <= compact[1].left && compact[1].right <= 54);
        assert!(pair_rects(220, 100, 40, 6, 21, 16, 24, 34, 6, 4, 2, SideNavMode::Off).is_none());
    }
}
