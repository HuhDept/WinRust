use super::*;

// Reserve the lock and a grabbable gap even when all tabs have to shrink.
pub(crate) fn min_fence_width(n: usize) -> i32 {
    sc(TITLE_INSET) + n as i32 * (sc(64) + sc(TAB_GAP)) + sc(PLUS_W) + sc(PLUS_TRAILING_GAP)
        + sc(24) + sc(TITLE_INSET).max(sc(EDGE)).max(6)
}

pub(crate) fn tab_widths(sheets: &[Sheet], w: i32) -> Vec<i32> {
    let mut spare = (w - min_fence_width(sheets.len())).max(0);
    sheets.iter().map(|s| {
        let wanted = sc((s.title.chars().count() as i32 * 10 + 24).clamp(64, 150));
        let extra = (wanted - sc(64)).min(spare);
        spare -= extra;
        sc(64) + extra
    }).collect()
}

pub(crate) fn plus_left(widths: &[i32]) -> i32 {
    sc(TITLE_INSET) + widths.iter().map(|w| w + sc(TAB_GAP)).sum::<i32>()
}

pub(crate) fn tab_insert_slot(x: i32, widths: &[i32]) -> usize {
    let mut left = sc(TITLE_INSET);
    for (k, &width) in widths.iter().enumerate() {
        if x <= left + width / 2 { return k; }
        left += width + sc(TAB_GAP);
    }
    widths.len()
}

pub(crate) fn tab_marker_x(slot: usize, widths: &[i32]) -> i32 {
    plus_left(&widths[..slot.min(widths.len())]) - sc(TAB_GAP) / 2
}

/// The tab under a title-bar x (client pixels), or None on the gaps, the "+" button and the blank bar.
pub(crate) fn tab_under(x: i32, widths: &[i32]) -> Option<usize> {
    let mut left = sc(TITLE_INSET);
    for (k, &width) in widths.iter().enumerate() {
        if x >= left && x < left + width { return Some(k); }
        left += width + sc(TAB_GAP);
    }
    None
}
