//! Pure geometry and layout math for the Windows 8.1 Metro Start menu (logical px, host-testable).

use super::*;

use crate::fly::tiles_engine::TileSize;

/// Logical rectangle before DPI scaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LRect {
    pub(crate) left: i32,
    pub(crate) top: i32,
    pub(crate) right: i32,
    pub(crate) bottom: i32,
}

impl LRect {
    pub(crate) const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }
    pub(crate) fn to_phys(self) -> RECT {
        r(self.left, self.top, self.right, self.bottom)
    }
    pub(crate) fn shifted_y(self, dy: i32) -> Self {
        Self { top: self.top + dy, bottom: self.bottom + dy, ..self }
    }
    pub(crate) fn clip_y(self, min_y: i32, max_y: i32) -> Option<Self> {
        let top = self.top.max(min_y);
        let bottom = self.bottom.min(max_y);
        (bottom > top).then_some(Self { top, bottom, ..self })
    }
}

/// Header rectangles in logical px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeaderLayout {
    pub(crate) title: LRect,
    pub(crate) search_btn: LRect,
    pub(crate) power_btn: LRect,
    pub(crate) search_bar: Option<LRect>,
}

/// Footer rectangles in logical px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FooterLayout {
    pub(crate) toggle_btn: LRect,
    pub(crate) hint: LRect,
    pub(crate) confirm_cancel: LRect,
    pub(crate) confirm_go: LRect,
}

/// One placed Metro tile in the Tiles view (content-relative logical coords).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlacedTile {
    pub(crate) slot: usize,
    pub(crate) is_pin: bool,
    pub(crate) index: usize,
    pub(crate) rc: LRect,
}

/// One placed node in the All Apps / Search view (content-relative logical coords).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AllAppsNode {
    Letter { label: String, rc: LRect },
    App { filtered_idx: usize, slot: usize, rc: LRect },
}

/// Wide/fullscreen threshold in logical px (above the 680 px floating panel).
const WIDE_THRESHOLD: i32 = 800;

/// Responsive horizontal outer margin in logical px.
pub(crate) fn side_margin(w: i32) -> i32 {
    if w > WIDE_THRESHOLD { (w / 14).clamp(48, 120) } else { MARGIN }
}

/// Responsive header height in logical px.
pub(crate) fn header_h(w: i32) -> i32 {
    if w > WIDE_THRESHOLD { 96 } else { HEADER_H }
}

/// Responsive footer height in logical px.
pub(crate) fn footer_h(w: i32) -> i32 {
    if w > WIDE_THRESHOLD { 60 } else { FOOTER_H }
}

/// Responsive tile column count: 4 in panel mode, scales cleanly across wide/fullscreen monitors.
pub(crate) fn tile_cols(w: i32) -> usize {
    if w <= WIDE_THRESHOLD {
        return TILE_COLS;
    }
    let avail = (w - 2 * side_margin(w)).max(160);
    let cols = (avail + TILE_GAP) / (168 + TILE_GAP);
    cols.clamp(TILE_COLS as i32, 10) as usize
}

/// Responsive All Apps column count (always 1 during active text search).
pub(crate) fn all_apps_cols(w: i32, search_mode: bool) -> usize {
    if search_mode {
        return 1;
    }
    let avail = (w - 2 * side_margin(w)).max(100);
    if w <= WIDE_THRESHOLD {
        return if avail >= 360 { ALL_APPS_COLS } else { 1 };
    }
    let cols = (avail + APP_COL_GAP) / (260 + APP_COL_GAP);
    cols.clamp(ALL_APPS_COLS as i32, 6) as usize
}

/// Number of fallback catalog tiles shown when no pins exist yet.
pub(crate) fn fallback_tile_cap(w: i32) -> usize {
    if w > WIDE_THRESHOLD { tile_cols(w) * 4 } else { FALLBACK_TILE_CAP }
}

pub(crate) fn header_layout(w: i32, search_active: bool) -> HeaderLayout {
    let m = side_margin(w);
    let hh = header_h(w);
    let btn_top = (hh - HEADER_BTN) / 2;
    let power_right = w - m;
    let power_left = power_right - HEADER_BTN;
    let search_right = power_left - HEADER_BTN_GAP;
    let search_left = search_right - HEADER_BTN;
    let title = LRect::new(m, 12, (search_left - 12).max(m + 40), hh - 8);
    let search_btn = LRect::new(search_left, btn_top, search_right, btn_top + HEADER_BTN);
    let power_btn = LRect::new(power_left, btn_top, power_right, btn_top + HEADER_BTN);
    let search_bar = search_active.then(|| LRect::new(m, hh, w - m, hh + SEARCH_BAR_H));
    HeaderLayout { title, search_btn, power_btn, search_bar }
}

pub(crate) fn viewport_top(w: i32, search_active: bool) -> i32 {
    let hh = header_h(w);
    if search_active { hh + SEARCH_BAR_H + SEARCH_BAR_GAP } else { hh + 4 }
}

pub(crate) fn viewport_bottom(w: i32, h: i32) -> i32 {
    (h - footer_h(w)).max(viewport_top(w, false))
}

pub(crate) fn viewport_h(w: i32, h: i32, search_active: bool) -> i32 {
    (viewport_bottom(w, h) - viewport_top(w, search_active)).max(0)
}

pub(crate) fn footer_layout(w: i32, h: i32) -> FooterLayout {
    let m = side_margin(w);
    let fh = footer_h(w);
    let top = h - fh;
    let btn_sz = 32;
    let btn_top = top + (fh - btn_sz) / 2;
    let toggle_btn = LRect::new(m, btn_top, m + btn_sz, btn_top + btn_sz);
    let confirm_w = 104;
    let confirm_gap = 6;
    let confirm_go = LRect::new(w - m - confirm_w, btn_top, w - m, btn_top + btn_sz);
    let confirm_cancel = LRect::new(confirm_go.left - confirm_gap - confirm_w, btn_top, confirm_go.left - confirm_gap, btn_top + btn_sz);
    let hint = LRect::new(toggle_btn.right + 12, top, (confirm_cancel.left - 8).max(toggle_btn.right + 12), h);
    FooterLayout { toggle_btn, hint, confirm_cancel, confirm_go }
}

/// Power dropdown right-aligned directly below the header Power button.
pub(crate) fn power_menu_rect(w: i32, _h: i32, n: usize) -> LRect {
    let m = side_margin(w);
    let hdr = header_layout(w, false);
    let right = hdr.power_btn.right;
    let top = hdr.power_btn.bottom + 4;
    let height = n as i32 * POWER_ROW_H + 2 * POWER_MENU_PAD;
    LRect::new((right - POWER_MENU_W).max(m), top, right, top + height)
}

pub(crate) fn power_menu_row(menu: LRect, i: usize) -> LRect {
    let top = menu.top + POWER_MENU_PAD + i as i32 * POWER_ROW_H;
    LRect::new(menu.left + POWER_MENU_PAD, top, menu.right - POWER_MENU_PAD, top + POWER_ROW_H)
}

pub(crate) fn power_menu_rows(w: i32, h: i32, total: usize) -> usize {
    let top = header_layout(w, false).power_btn.bottom + 4;
    let avail = (viewport_bottom(w, h) - top - 2 * POWER_MENU_PAD).max(0);
    ((avail / POWER_ROW_H.max(1)).max(0) as usize).min(total)
}

/// Lays out a responsive Metro tile grid in content-relative coordinates (y starts at 0).
/// Returns `(placed_tiles, content_height)`.
/// Lays out a responsive Metro tile grid in content-relative coordinates (y starts at 0).
/// Returns `(placed_tiles, content_height)`.
pub(crate) fn layout_tiles(w: i32, count: usize, is_pin: bool) -> (Vec<PlacedTile>, i32) {
/// Live Tile sizes (in engine sub-cells) for tiles `0..count`: the user's overrides, else the default.
pub(crate) fn custom_tile_sizes(count: usize) -> Vec<crate::fly::tiles_engine::TileItem> {
    (0..count)
        .map(|i| crate::fly::tiles_engine::TileItem {
            id: i.to_string(),
            label: String::new(),
            size: super::custom_tile_size(i).unwrap_or_default(),
            group: 0,
            accent_rgb: 0,
        })
        .collect()
}

/// Packed Live Tile geometry as `LRect`s in content coords: the engine's `pack_tiles` when any
/// tile has a custom size, else the uniform grid of `layout_tiles` (current behavior by default).
pub(crate) fn tile_rects(w: i32, count: usize, is_pin: bool) -> (Vec<LRect>, i32) {
    let sizes = custom_tile_sizes(count);
    let m = side_margin(w);
    if sizes.iter().any(|t| t.size != crate::fly::tiles_engine::TileSize::default()) {
        let (placed, _, ch) = crate::fly::tiles_engine::pack_tiles(&sizes, crate::fly::tiles_engine::FlowAxis::HorizontalGroups, 6);
        let rects = placed.iter().map(|t| LRect::new(t.x + m, t.y, t.x + m + t.w, t.y + t.h)).collect();
        (rects, ch)
    } else {
        let (lt, ch) = layout_tiles(w, count, is_pin);
        (lt.iter().map(|t| t.rc).collect(), ch)
    }
}

/// Lays out a responsive Metro tile grid in content-relative coordinates (y starts at 0).
/// Returns `(placed_tiles, content_height)`.
pub(crate) fn layout_tiles(w: i32, count: usize, is_pin: bool) -> (Vec<PlacedTile>, i32) {
    if count == 0 {
        return (Vec::new(), 0);
    }
    let m = side_margin(w);
    let cols = tile_cols(w);
    let avail_w = (w - 2 * m).max(cols as i32);
    let col_w = ((avail_w - (cols as i32 - 1) * TILE_GAP) / cols as i32).max(40);
    let tile_h = if w > WIDE_THRESHOLD { 112 } else { TILE_H };
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let col = (i % cols) as i32;
        let row = (i / cols) as i32;
        let left = m + col * (col_w + TILE_GAP);
        let top = row * (tile_h + TILE_GAP);
        out.push(PlacedTile {
            slot: i,
            is_pin,
            index: i,
            rc: LRect::new(left, top, left + col_w, top + tile_h),
        });
    }
    let rows = count.div_ceil(cols) as i32;
    let content_h = rows * tile_h + (rows - 1).max(0) * TILE_GAP + 8;
    (out, content_h)
}

/// Lays out All Apps (multi-column grouped by initial letter) or Search results (1-column flat list).
/// `entries` is `(filtered_idx, bucket_label)` in display order.
pub(crate) fn layout_all_apps(w: i32, entries: &[(usize, String)], search_mode: bool) -> (Vec<AllAppsNode>, i32) {
    if entries.is_empty() {
        return (Vec::new(), 0);
    }
    let m = side_margin(w);
    let mut nodes = Vec::with_capacity(entries.len() + 16);
    let mut y = 0;
    if search_mode {
        for (slot, (fidx, _)) in entries.iter().enumerate() {
            nodes.push(AllAppsNode::App {
                filtered_idx: *fidx,
                slot,
                rc: LRect::new(m, y, w - m, y + APP_ROW_H),
            });
            y += APP_ROW_H;
        }
        return (nodes, y + 8);
    }
    let avail_w = (w - 2 * m).max(100);
    let cols = all_apps_cols(w, false);
    let col_w = ((avail_w - (cols as i32 - 1) * APP_COL_GAP) / cols as i32).max(80);
    let mut col = 0usize;
    let mut last_bucket: Option<&str> = None;
    for (slot, (fidx, bucket)) in entries.iter().enumerate() {
        if last_bucket != Some(bucket.as_str()) {
            if col > 0 {
                y += APP_ROW_H;
                col = 0;
            }
            if last_bucket.is_some() {
                y += LETTER_GAP;
            }
            nodes.push(AllAppsNode::Letter {
                label: bucket.clone(),
                rc: LRect::new(m, y, m + LETTER_BOX, y + LETTER_BOX),
            });
            y += LETTER_BOX + 4;
            last_bucket = Some(bucket.as_str());
        }
        let left = m + col as i32 * (col_w + APP_COL_GAP);
        nodes.push(AllAppsNode::App {
            filtered_idx: *fidx,
            slot,
            rc: LRect::new(left, y, left + col_w, y + APP_ROW_H),
        });
        col += 1;
        if col >= cols {
            col = 0;
            y += APP_ROW_H;
        }
    }
    if col > 0 {
        y += APP_ROW_H;
    }
    (nodes, y + 8)
}

pub(crate) fn max_scroll(content_h: i32, vp_h: i32) -> i32 {
    (content_h - vp_h).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_footer_stay_within_panel_at_all_heights() {
        for (w, h) in [(METRO_W, METRO_MIN_H), (METRO_W, 460), (METRO_W, METRO_MAX_H), (1366, 768), (1920, 1080)] {
            let m = side_margin(w);
            for search in [false, true] {
                let hdr = header_layout(w, search);
                assert!(hdr.title.left >= m && hdr.title.right < hdr.search_btn.left);
                assert!(hdr.search_btn.right < hdr.power_btn.left);
                assert_eq!(hdr.power_btn.right, w - m);
                assert_eq!(hdr.search_bar.is_some(), search);
                if let Some(sb) = hdr.search_bar {
                    assert!(sb.left >= m && sb.right <= w - m);
                    assert!(sb.bottom <= viewport_top(w, search));
                }
                let ft = footer_layout(w, h);
                assert!(ft.toggle_btn.top >= viewport_bottom(w, h));
                assert!(ft.toggle_btn.bottom <= h);
                assert!(ft.confirm_cancel.right < ft.confirm_go.left);
                assert_eq!(ft.confirm_go.right, w - m);
            }
        }
    }

    #[test]
    fn tile_grid_scales_columns_and_never_overlaps_in_panel_or_fullscreen() {
        assert_eq!(tile_cols(METRO_W), 4);
        assert!(tile_cols(1366) >= 6);
        assert!(tile_cols(1920) >= 8);
        for (w, count) in [(METRO_W, 10), (1366, 18), (1920, 24)] {
            let m = side_margin(w);
            let cols = tile_cols(w);
            let (tiles, content_h) = layout_tiles(w, count, true);
            assert_eq!(tiles.len(), count);
            for (i, t) in tiles.iter().enumerate() {
                assert!(t.rc.left >= m && t.rc.right <= w - m, "tile {i} out of bounds at w={w}");
                assert!(t.rc.right > t.rc.left && t.rc.bottom > t.rc.top);
                if i + 1 < count && (i + 1) % cols != 0 {
                    assert_eq!(t.rc.right + TILE_GAP, tiles[i + 1].rc.left);
                    assert_eq!(t.rc.top, tiles[i + 1].rc.top);
                }
                if i + cols < count {
                    assert_eq!(t.rc.bottom + TILE_GAP, tiles[i + cols].rc.top);
                }
            }
            assert!(content_h >= tiles[count - 1].rc.bottom);
        }
    }

    #[test]
    fn all_apps_groups_by_letter_in_panel_and_fullscreen_without_overlap() {
        assert_eq!(all_apps_cols(METRO_W, false), 2);
        assert!(all_apps_cols(1366, false) >= 3);
        assert!(all_apps_cols(1920, false) >= 5);
        assert_eq!(all_apps_cols(1920, true), 1);

        let entries: Vec<(usize, String)> = (0..8).map(|i| (i, if i < 6 { "A" } else { "B" }.to_string())).collect();
        for w in [METRO_W, 1366, 1920] {
            let m = side_margin(w);
            let (nodes, h) = layout_all_apps(w, &entries, false);
            assert!(h > 0);
            let letters: Vec<_> = nodes.iter().filter(|n| matches!(n, AllAppsNode::Letter { .. })).collect();
            assert_eq!(letters.len(), 2);
            let apps: Vec<LRect> = nodes.iter().filter_map(|n| match n {
                AllAppsNode::App { rc, .. } => Some(*rc),
                _ => None,
            }).collect();
            assert_eq!(apps.len(), 8);
            for (i, rc) in apps.iter().enumerate() {
                assert!(rc.left >= m && rc.right <= w - m);
                for other in &apps[i + 1..] {
                    let overlap_x = rc.left < other.right && rc.right > other.left;
                    let overlap_y = rc.top < other.bottom && rc.bottom > other.top;
                    assert!(!(overlap_x && overlap_y), "overlapping app rows at w={w}");
                }
            }
        }

        let (snodes, sh) = layout_all_apps(1920, &entries, true);
        assert_eq!(snodes.len(), 8);
        assert_eq!(sh, 8 * APP_ROW_H + 8);
    }

    #[test]
    fn power_menu_sits_below_power_button_and_fits_panel() {
        for (w, h) in [(METRO_W, METRO_MIN_H), (METRO_W, METRO_MAX_H), (1366, 768), (1920, 1080)] {
            let n = power_menu_rows(w, h, 5);
            assert_eq!(n, 5);
            let menu = power_menu_rect(w, h, n);
            let hdr = header_layout(w, false);
            assert_eq!(menu.right, hdr.power_btn.right);
            assert!(menu.top > hdr.power_btn.bottom);
            assert!(menu.bottom <= viewport_bottom(w, h));
            let last = power_menu_row(menu, n - 1);
            assert!(last.bottom <= menu.bottom);
        }
    }
}
