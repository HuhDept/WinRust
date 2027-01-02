use super::*;

/// A tab's preferred width: the painted title plus comfortable side padding, capped so a long title stays a tab.
pub(crate) fn tab_width(s: &Sheet) -> i32 {
    let text = unsafe { tab_title_width(&s.title) };
    (text + 2 * sc(16)).clamp(sc(64), sc(150))
}

/// Minimum title-bar width: every tab at its minimum width, plus "+", the lock and a grabbable trailing gap.
fn title_bar_min_width(sheets: &[Sheet]) -> i32 {
    sc(TITLE_INSET) + sheets.len() as i32 * (sc(64) + sc(TAB_GAP)) + sc(PLUS_W) + sc(PLUS_TRAILING_GAP)
        + sc(24) + sc(TITLE_INSET).max(sc(EDGE)).max(6)
}

/// The fence minimum width: the title bar's minimum, rounded UP to an exact whole number of icon columns for the
/// active sheet (at least two), so the body never ends with an empty strip that could hold another column.
pub(crate) fn min_fence_width(sheets: &[Sheet], active: usize) -> i32 {
    let title = title_bar_min_width(sheets);
    let Some((cw, _)) = icon_grid_metrics(sheets.get(active)) else { return title; };
    let pad2 = 2 * sc(PAD);
    let floor = title.max(pad2 + 2 * cw);
    let cols = ((floor - pad2 + cw - 1) / cw).max(2);
    pad2 + cols * cw
}

/// Physical icon cell width for an icons sheet (None for list sheets).
pub(crate) fn icon_grid_metrics(sheet: Option<&Sheet>) -> Option<(i32, i32)> {
    let s = sheet.filter(|s| s.view == View::Icons)?;
    let (_, cw, _) = fence_metrics(s.scale);
    Some((sc(cw).max(1), sc(PAD)))
}

/// Rounds a proposed fence width to the nearest exact icon-column width.
pub(crate) fn snap_width_to_columns(w: i32, cw: i32) -> i32 {
    let pad2 = 2 * sc(PAD);
    let cols = (((w - pad2).max(0) + cw / 2) / cw).max(1);
    pad2 + cols * cw
}

/// Keeps a stored or automatic width on a column boundary (icons view) and never below the dynamic minimum.
pub(crate) fn snap_fence_width(sheets: &[Sheet], active: usize, w: i32) -> i32 {
    let min = min_fence_width(sheets, active);
    match icon_grid_metrics(sheets.get(active)) {
        Some((cw, _)) => snap_width_to_columns(w, cw).max(min),
        None => w.max(min),
    }
}

pub(crate) fn tab_widths(sheets: &[Sheet], w: i32) -> Vec<i32> {
    let min = sc(64);
    let spare = (w - title_bar_min_width(sheets)).max(0);
    let wants: Vec<i32> = sheets.iter().map(|s| (tab_width(s) - min).max(0)).collect();
    let total: i32 = wants.iter().sum();
    if total <= spare {
        return wants.into_iter().map(|x| min + x).collect();
    }
    if total == 0 {
        return vec![min; sheets.len()];
    }
    let mut alloc: Vec<i32> = wants.iter().map(|&x| (x as i64 * spare as i64 / total as i64) as i32).collect();
    let mut used: i32 = alloc.iter().sum();
    for (slot, &want) in alloc.iter_mut().zip(&wants) {
        let room = (want - *slot).max(0).min(spare - used);
        *slot += room;
        used += room;
    }
    alloc.into_iter().map(|x| min + x).collect()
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

/// The sheet tab index under a fence-client point, or None outside the title bar or between tabs.
pub(crate) fn tab_at(pt: POINT, widths: &[i32]) -> Option<usize> {
    if pt.y < 0 || pt.y >= title_h() { return None; }
    tab_under(pt.x, widths)
}
