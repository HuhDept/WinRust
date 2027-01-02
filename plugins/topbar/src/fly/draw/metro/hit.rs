//! Hit-testing, scroll limits, and keyboard navigation for the Windows 8.1 Metro Start menu.

use super::*;
use super::layout::{
    AllAppsNode, LRect, fallback_tile_cap, footer_layout, header_layout, layout_all_apps,
    max_scroll, next_all_apps_slot, power_menu_rect, power_menu_row, power_menu_rows,
    tile_cols, tile_rects, viewport_bottom, viewport_h, viewport_top,
};

/// Whether Metro is currently showing the All Apps / Search list rather than the Tiles grid.
pub(crate) fn showing_list() -> bool {
    all_apps() || QUERY.with_borrow(|q| !q.is_empty())
}

/// Whether the search input bar is visible in the header.
pub(crate) fn search_active() -> bool {
    search_open() || QUERY.with_borrow(|q| !q.is_empty()) || ime::composing()
}

/// How many top-level pins are active in Metro Tiles view (0 when in All Apps / Search or when no pins exist).
pub(crate) fn metro_pin_count() -> usize {
    if showing_list() {
        return 0;
    }
    visible_pin_count(true)
}

/// Pure helper: maps a Metro Tiles slot to `None` (Desktop tile at slot 0) or `Some(idx)` (0-based pin/app index).
pub(crate) fn tile_slot_target(slot: usize) -> Option<usize> {
    slot.checked_sub(1)
}

/// Pure helper: returns the hit-test `Act` for a Metro Tiles slot (`0` is always `Act::MetroDesktop`).
pub(super) fn tile_slot_act(slot: usize, is_pin: bool) -> Act {
    match tile_slot_target(slot) {
        None => Act::MetroDesktop,
        Some(idx) if is_pin => Act::PinItem(idx),
        Some(idx) => Act::App(idx),
    }
}

/// Total selectable items in the current Metro view.
pub(crate) fn metro_item_count() -> usize {
    if showing_list() {
        let f = filtered();
        let skip = if QUERY.with_borrow(|q| q.is_empty()) { SEG.get().n.min(f.len()) } else { 0 };
        f.len() - skip
    } else {
        let pins = metro_pin_count();
        let cap = fallback_tile_cap(size(Kind::Start).0);
        let base = if pins > 0 { pins } else { filtered().len().min(cap) };
        base + 1
    }
}

/// Builds All Apps or Search entries from `(filtered_idx, bucket)` pairs.
/// When `q_empty`, drops the `recent_skip` prepended recent rows (already present in the A-Z list)
/// and stably groups by bucket so letter headers never duplicate even with `Opt::StartRecent` enabled.
pub(crate) fn build_all_apps_entries(items: &[(usize, String)], recent_skip: usize, q_empty: bool) -> Vec<(usize, String)> {
    if !q_empty {
        return items.to_vec();
    }
    let mut out = items[recent_skip.min(items.len())..].to_vec();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// Bucketed entries for All Apps / Search view `(filtered_idx, letter_bucket)`.
pub(crate) fn all_apps_entries() -> Vec<(usize, String)> {
    let f = filtered();
    let q_empty = QUERY.with_borrow(|q| q.is_empty());
    let recent_skip = if q_empty { SEG.get().n } else { 0 };
    let profile = crate::start_index::profile_for(crate::start_index::system_locale());
    let apps = lock_apps();
    let raw: Vec<(usize, String)> = f
        .iter()
        .enumerate()
        .map(|(fidx, &ai)| {
            let bucket = if q_empty {
                apps.get(ai).map_or_else(|| "#".to_string(), |a| profile.letter_bucket(&a.name))
            } else {
                String::new()
            };
            (fidx, bucket)
        })
        .collect();
    build_all_apps_entries(&raw, recent_skip, q_empty)
}

/// Content height (logical px) of the current Metro view.
pub(crate) fn content_height(w: i32) -> i32 {
    if showing_list() {
        let entries = all_apps_entries();
        let search_mode = QUERY.with_borrow(|q| !q.is_empty());
        layout_all_apps(w, &entries, search_mode).1
    } else {
        let pins = metro_pin_count();
        let base = if pins > 0 { pins } else { filtered().len().min(fallback_tile_cap(w)) };
        tile_rects(w, base + 1, pins > 0).1
    }
}

pub(crate) fn metro_max_scroll(w: i32, h: i32) -> i32 {
    max_scroll(content_height(w), viewport_h(w, h, search_active()))
}

/// Builds all hit-test rectangles for `Kind::Start` when Metro Start is active.
pub(in crate::fly) fn metro_rects(w: i32, h: i32) -> Vec<(RECT, Act)> {
    let search_on = search_active();
    let hdr = header_layout(w, search_on);
    let ft = footer_layout(w, h);
    let vp_top = viewport_top(w, search_on);
    let vp_bot = viewport_bottom(w, h);
    let sy = SCROLL_Y.get();
    let mut v = Vec::with_capacity(48);

    // Viewport items first (header/footer/overlays added after so they win on overlap).
    if showing_list() {
        let entries = all_apps_entries();
        let search_mode = QUERY.with_borrow(|q| !q.is_empty());
        let (nodes, _) = layout_all_apps(w, &entries, search_mode);
        for node in nodes {
            if let AllAppsNode::App { filtered_idx, rc, .. } = node
                && let Some(vis) = rc.shifted_y(vp_top - sy).clip_y(vp_top, vp_bot) {
                    v.push((vis.to_phys(), Act::App(filtered_idx)));
                }
        }
    } else {
        let pins = metro_pin_count();
        let (base, is_pin) = if pins > 0 { (pins, true) } else { (filtered().len().min(fallback_tile_cap(w)), false) };
        let (tiles, _) = tile_rects(w, base + 1, is_pin);
        for (i, t) in tiles.iter().enumerate() {
            if let Some(vis) = t.shifted_y(vp_top - sy).clip_y(vp_top, vp_bot) {
                v.push((vis.to_phys(), tile_slot_act(i, is_pin)));
            }
        }
    }

    // Header buttons.
    v.push((hdr.search_btn.to_phys(), Act::MetroSearch));
    v.push((hdr.power_btn.to_phys(), Act::PowerMenu));

    // Footer view toggle (hidden during active text search).
    if QUERY.with_borrow(|q| q.is_empty()) {
        v.push((ft.toggle_btn.to_phys(), Act::MetroToggleView));
    }

    // Power confirmation buttons in the footer when armed.
    if asks_power() {
        v.push((ft.confirm_cancel.to_phys(), Act::PowerNo));
        v.push((ft.confirm_go.to_phys(), Act::PowerGo(CONFIRM.get() as u8)));
    }

    // Power dropdown menu overlay.
    if POWER_MENU.get() && !asks_power() {
        let pw = power_order();
        let n = power_menu_rows(w, h, pw.len());
        if n > 0 {
            v.push((LRect::new(0, 0, w, h).to_phys(), Act::PowerMenuClose));
            let menu = power_menu_rect(w, h, n);
            for (i, &p) in pw.iter().take(n).enumerate() {
                v.push((power_menu_row(menu, i).to_phys(), Act::Power(p)));
            }
            v.push((hdr.power_btn.to_phys(), Act::PowerMenu));
        }
    }

    // Open Pinned Group card overlay (same card as the other Start layouts).
    if QUERY.with_borrow(|q| q.is_empty())
        && let Some((og, _, members)) = open_group_snapshot() {
            let vis_rows = group_visible_rows(h, members.len());
            let card = group_card_rect(w, h, members.len());
            v.push((r(0, 0, w, h), Act::PinGroupBackdrop));
            v.push((card, Act::PinGroupCard));
            v.push((group_title_rect(card), Act::PinGroupTitle));
            for j in 0..members.len() {
                if let Some(mrc) = group_member_rect(card, j, og.scroll_row, vis_rows) {
                    v.push((mrc, Act::PinGroupMember(j)));
                }
            }
        }

    v
}

/// Pure arrow-key step in a grid of `cols` columns with `total` items.
pub(crate) fn next_grid_index(cur: usize, total: usize, cols: usize, key: u16) -> Option<usize> {
    if total == 0 || cols == 0 {
        return None;
    }
    let cur = cur.min(total - 1);
    let next = match key {
        VK_LEFT => cur.saturating_sub(1),
        VK_RIGHT => (cur + 1).min(total - 1),
        VK_UP => cur.saturating_sub(cols),
        VK_DOWN => (cur + cols).min(total - 1),
        _ => return None,
    };
    Some(next)
}

/// Pure scroll adjustment so `[item_top, item_bottom]` stays inside `[sy, sy + vp_h]`.
pub(crate) fn scroll_to_fit(sy: i32, item_top: i32, item_bottom: i32, vp_h: i32, max_sy: i32) -> i32 {
    let mut next = sy;
    if item_top < next {
        next = item_top;
    } else if item_bottom > next + vp_h {
        next = item_bottom - vp_h;
    }
    next.clamp(0, max_sy.max(0))
}

/// Moves keyboard selection in Metro Start and scrolls the viewport to keep it visible.
pub(crate) fn metro_move_sel(w: i32, h: i32, wp: usize) -> bool {
    let total = metro_item_count();
    if total == 0 {
        return false;
    }
    let key = wp as u16;
    let list_mode = showing_list();
    let was_chosen = CHOSEN.get();
    let cur = if was_chosen { SEL.get().min(total - 1) } else { 0 };
    let list_layout = list_mode.then(|| {
        let entries = all_apps_entries();
        let search_mode = QUERY.with_borrow(|q| !q.is_empty());
        layout_all_apps(w, &entries, search_mode)
    });
    let next = if was_chosen {
        if let Some((ref nodes, _)) = list_layout {
            let Some(n) = next_all_apps_slot(nodes, cur, key) else { return false };
            n
        } else {
            let Some(n) = next_grid_index(cur, total, tile_cols(w), key) else { return false };
            n
        }
    } else if matches!(key, VK_DOWN | VK_RIGHT) {
        0
    } else if matches!(key, VK_UP | VK_LEFT) {
        total - 1
    } else {
        return false;
    };
    SEL.set(next);
    CHOSEN.set(true);

    let vp_h = viewport_h(w, h, search_active());
    let (item_top, item_bot, content_h) = if let Some((nodes, ch)) = list_layout {
        let rc = nodes.into_iter().find_map(|n| match n {
            AllAppsNode::App { slot, rc, .. } if slot == next => Some(rc),
            _ => None,
        });
        rc.map_or((0, 0, ch), |r| (r.top, r.bottom, ch))
    } else {
        let pins = metro_pin_count();
        let rects = tile_rects(w, total, pins > 0);
        rects.0.get(next).map_or((0, 0, rects.1), |t| (t.top, t.bottom, rects.1))
    };
    let next_sy = scroll_to_fit(SCROLL_Y.get(), item_top, item_bot, vp_h, max_scroll(content_h, vp_h));
    SCROLL_Y.set(next_sy);
    true
}

/// Activates the currently selected Metro item on Enter.
pub(crate) unsafe fn metro_activate_sel(w: i32) -> bool {
    let total = metro_item_count();
    if total == 0 {
        return false;
    }
    let sel = SEL.get().min(total - 1);
    if !showing_list() {
        let Some(idx) = tile_slot_target(sel) else {
            POWER_MENU.set(false);
            close();
            return true;
        };
        if metro_pin_count() > 0 {
            let item = lock_pins().items.get(idx).cloned();
            match item {
                Some(crate::start_pins::StartItem::App(path)) => {
                    launch_path(&path);
                    true
                }
                Some(crate::start_pins::StartItem::Group { .. }) => {
                    let rects = tile_rects(w, total, true);
                    let vp_top = viewport_top(w, search_active());
                    let from = rects
                        .0
                        .get(sel)
                        .map(|t| t.shifted_y(vp_top - SCROLL_Y.get()).to_phys())
                        .unwrap_or_else(|| r(w / 2 - 60, vp_top, w / 2 + 60, vp_top + TILE_H));
                    open_pin_group_at(idx, from);
                    false
                }
                None => false,
            }
        } else {
            launch(idx)
        }
    } else {
        let entries = all_apps_entries();
        entries.get(sel).is_some_and(|&(fidx, _)| launch(fidx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_navigation_moves_within_bounds() {
        assert_eq!(next_grid_index(0, 10, 4, VK_RIGHT), Some(1));
        assert_eq!(next_grid_index(0, 10, 4, VK_DOWN), Some(4));
        assert_eq!(next_grid_index(0, 10, 4, VK_LEFT), Some(0));
        assert_eq!(next_grid_index(0, 10, 4, VK_UP), Some(0));
        assert_eq!(next_grid_index(7, 10, 4, VK_DOWN), Some(9));
        assert_eq!(next_grid_index(9, 10, 4, VK_RIGHT), Some(9));
        assert_eq!(next_grid_index(5, 10, 4, VK_UP), Some(1));
        assert_eq!(next_grid_index(0, 0, 4, VK_DOWN), None);
    }

    #[test]
    fn scroll_to_fit_clamps_above_and_below_viewport() {
        assert_eq!(scroll_to_fit(0, 20, 100, 300, 500), 0);
        assert_eq!(scroll_to_fit(0, 350, 450, 300, 500), 150);
        assert_eq!(scroll_to_fit(200, 80, 160, 300, 500), 80);
        assert_eq!(scroll_to_fit(0, 700, 900, 300, 500), 500);
    }

    #[test]
    fn all_apps_entries_skip_prepended_recent_and_avoid_duplicate_letter_headers() {
        // Simulate StartRecent prepending two recent apps ("Z", "C") before the A-Z list.
        let raw = vec![
            (0, "Z".to_string()),
            (1, "C".to_string()),
            (2, "A".to_string()),
            (3, "C".to_string()),
            (4, "B".to_string()),
            (5, "Z".to_string()),
        ];
        let grouped = build_all_apps_entries(&raw, 2, true);
        assert_eq!(grouped, vec![
            (2, "A".to_string()),
            (4, "B".to_string()),
            (3, "C".to_string()),
            (5, "Z".to_string()),
        ]);
        // Each letter bucket appears as a single contiguous run (no duplicate letter headers).
        let (nodes, _) = layout_all_apps(METRO_W, &grouped, false);
        let letters: Vec<&str> = nodes.iter().filter_map(|n| match n {
            AllAppsNode::Letter { label, .. } => Some(label.as_str()),
            _ => None,
        }).collect();
        assert_eq!(letters, vec!["A", "B", "C", "Z"]);

        // Active search preserves relevance order without skipping or re-sorting.
        let search = build_all_apps_entries(&raw, 2, false);
        assert_eq!(search, raw);
    }

    #[test]
    fn desktop_tile_is_always_slot_zero_in_tiles_view_and_absent_in_all_apps() {
        reset_state();
        QUERY.set(String::new());
        SCROLL_Y.set(0);
        // Even with 0 pins and 0 apps, Tiles view always includes the Desktop tile at slot 0.
        assert!(!showing_list());
        assert_eq!(tile_slot_target(0), None);
        assert_eq!(tile_slot_target(1), Some(0));
        assert!(tile_slot_act(0, true) == Act::MetroDesktop);
        assert!(tile_slot_act(0, false) == Act::MetroDesktop);
        assert!(tile_slot_act(1, true) == Act::PinItem(0));
        assert!(tile_slot_act(1, false) == Act::App(0));

        assert!(metro_item_count() >= 1);
        let rects = metro_rects(METRO_W, METRO_MIN_H);
        assert!(rects.iter().any(|(_, a)| *a == Act::MetroDesktop));

        // In All Apps view, the Desktop tile is not present.
        assert!(toggle_all_apps());
        assert!(showing_list());
        let list_rects = metro_rects(METRO_W, METRO_MIN_H);
        assert!(!list_rects.iter().any(|(_, a)| *a == Act::MetroDesktop));
        reset_state();
    }
}
