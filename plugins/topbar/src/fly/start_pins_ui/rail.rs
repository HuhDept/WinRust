//! Fixed first-letter navigation rail for the grouped All list: viewport geometry, independent scroll, active section and jump targets.

use std::cell::Cell;

/// Fixed viewport rail on the right of a grouped All list. `anchor` is the section header's content coordinate (the
/// same logical units as StartNode tops and SCROLL_Y); `top/bottom/left/right` are its viewport rectangle.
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

thread_local! {
    static RAIL_SCROLL: Cell<i32> = const { Cell::new(0) };
}

pub(in crate::fly) fn rail_scroll() -> i32 { RAIL_SCROLL.get() }
pub(in crate::fly) fn set_rail_scroll(v: i32) { RAIL_SCROLL.set(v); }
pub(in crate::fly) fn reset_rail_scroll() { RAIL_SCROLL.set(0); }

fn rail_item_height(vp_h: i32, n: usize) -> i32 {
    (vp_h / n.max(1) as i32).clamp(RAIL_ITEM_MIN, RAIL_ITEM_MAX)
}

/// How far the rail alone can scroll: all section labels stay in the rail, in page order, at a readable row height.
pub(in crate::fly) fn rail_scroll_limit(vp_h: i32, n: usize) -> i32 {
    (rail_item_height(vp_h, n) * n as i32 - vp_h).max(0)
}

fn rail_geometry_scrolled(w: i32, sections: &[(String, i32)], vp_top: i32, vp_h: i32, scroll: i32) -> Vec<StartRailItem> {
    if sections.len() < 2 || vp_h <= 0 { return Vec::new(); }
    let n = sections.len() as i32;
    let item_h = rail_item_height(vp_h, sections.len());
    let total = item_h * n;
    let scroll = scroll.clamp(0, (total - vp_h).max(0));
    let top = if total <= vp_h { vp_top + (vp_h - total) / 2 } else { vp_top - scroll };
    let right = w - 12;
    sections.iter().enumerate().map(|(i, (label, anchor))| StartRailItem {
        label: label.clone(), anchor: *anchor, top: top + i as i32 * item_h, left: right - RAIL_W, right, bottom: top + (i as i32 + 1) * item_h,
    }).collect()
}

/// Pure navigation geometry shared by painting and hit-testing. Items are viewport-fixed; the rail scrolls on its own
/// when its sections are taller than the viewport and never drops a label.
#[cfg(test)]
pub(in crate::fly) fn rail_geometry(w: i32, sections: &[(String, i32)], vp_top: i32, vp_h: i32) -> Vec<StartRailItem> {
    rail_geometry_scrolled(w, sections, vp_top, vp_h, 0)
}

/// The scrolling rail geometry: the list's SCROLL_Y does not move it; the wheel applies this offset.
pub(in crate::fly) fn rail_geometry_at_scroll(w: i32, sections: &[(String, i32)], vp_top: i32, vp_h: i32) -> Vec<StartRailItem> {
    rail_geometry_scrolled(w, sections, vp_top, vp_h, rail_scroll())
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
