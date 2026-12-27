//! Fixed first-letter navigation rail for the grouped All list: viewport geometry, active section and jump targets.

/// Fixed viewport rail on the right of a grouped All list. `anchor` is the section header's content coordinate (the
/// same logical units as StartNode tops and SCROLL_Y); `top/bottom/left/right` are its fixed viewport rectangle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::fly) struct StartRailItem {
    pub(in crate::fly) label: String,
    pub(in crate::fly) anchor: i32,
    pub(in crate::fly) top: i32,
    pub(in crate::fly) left: i32,
    pub(in crate::fly) right: i32,
    pub(in crate::fly) bottom: i32,
}
pub(in crate::fly) const RAIL_W: i32 = 22;
pub(in crate::fly) const RAIL_RESERVED: i32 = 26;
const RAIL_ITEM_MAX: i32 = 22;
const RAIL_ITEM_MIN: i32 = 14; // keep one logical font line of clear space between rail labels

/// Pure navigation geometry shared by painting and hit-testing. Items are viewport-fixed and centred vertically.
/// Locale letter sets can be larger than the rail: keep readable rows by sampling sections evenly (always including
/// the first and last); the letter grid remains the full index.
pub(in crate::fly) fn rail_geometry(w: i32, sections: &[(String, i32)], vp_top: i32, vp_h: i32) -> Vec<StartRailItem> {
    if sections.len() < 2 || vp_h <= 0 { return Vec::new(); }
    let capacity = (vp_h / RAIL_ITEM_MIN) as usize;
    if capacity < 2 { return Vec::new(); }
    let step = sections.len().div_ceil(capacity).max(1);
    let mut shown: Vec<usize> = (0..sections.len()).step_by(step).collect();
    let last = sections.len() - 1;
    if shown.last() != Some(&last) {
        if shown.len() == capacity { shown.pop(); }
        shown.push(last);
    }
    let n = shown.len() as i32;
    let item_h = (vp_h / n).clamp(RAIL_ITEM_MIN, RAIL_ITEM_MAX);
    let total = item_h * n;
    let top = vp_top + (vp_h - total) / 2;
    let right = w - 12;
    shown.into_iter().enumerate().map(|(i, at)| {
        let (label, anchor) = &sections[at];
        StartRailItem { label: label.clone(), anchor: *anchor, top: top + i as i32 * item_h, left: right - RAIL_W, right, bottom: top + (i as i32 + 1) * item_h }
    }).collect()
}

/// The rail item active at a logical scroll offset. At the very bottom the last section is active even when there is
/// not enough trailing content to bring its heading to the top edge.
pub(in crate::fly) fn active_rail(rail: &[StartRailItem], scroll: i32, max_scroll: i32) -> Option<usize> {
    if rail.is_empty() { return None; }
    if max_scroll > 0 && scroll >= max_scroll { return Some(rail.len() - 1); }
    Some(rail.iter().rposition(|s| s.anchor <= scroll + 2).unwrap_or(0))
}

pub(in crate::fly) fn rail_jump_target(rail: &[StartRailItem], idx: usize, max_scroll: i32) -> Option<i32> {
    let section = rail.get(idx)?;
    Some((section.anchor - 2).clamp(0, max_scroll.max(0)))
}
