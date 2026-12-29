//! Pure geometry and layout math for the Windows 8.1 Metro Start menu (logical px, host-testable).

use super::*;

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

pub(crate) fn header_layout(w: i32, search_active: bool) -> HeaderLayout {
    let btn_top = (HEADER_H - HEADER_BTN) / 2;
    let power_right = w - MARGIN;
    let power_left = power_right - HEADER_BTN;
    let search_right = power_left - HEADER_BTN_GAP;
    let search_left = search_right - HEADER_BTN;
    let title = LRect::new(MARGIN, 12, (search_left - 12).max(MARGIN + 40), HEADER_H - 8);
    let search_btn = LRect::new(search_left, btn_top, search_right, btn_top + HEADER_BTN);
    let power_btn = LRect::new(power_left, btn_top, power_right, btn_top + HEADER_BTN);
    let search_bar = search_active.then(|| LRect::new(MARGIN, HEADER_H, w - MARGIN, HEADER_H + SEARCH_BAR_H));
    HeaderLayout { title, search_btn, power_btn, search_bar }
}

pub(crate) fn viewport_top(search_active: bool) -> i32 {
    if search_active { HEADER_H + SEARCH_BAR_H + SEARCH_BAR_GAP } else { HEADER_H + 4 }
}

pub(crate) fn viewport_bottom(h: i32) -> i32 {
    (h - FOOTER_H).max(viewport_top(false))
}

pub(crate) fn viewport_h(h: i32, search_active: bool) -> i32 {
    (viewport_bottom(h) - viewport_top(search_active)).max(0)
}

pub(crate) fn footer_layout(w: i32, h: i32) -> FooterLayout {
    let top = h - FOOTER_H;
    let btn_sz = 32;
    let btn_top = top + (FOOTER_H - btn_sz) / 2;
    let toggle_btn = LRect::new(MARGIN, btn_top, MARGIN + btn_sz, btn_top + btn_sz);
    let confirm_w = 104;
    let confirm_gap = 6;
    let confirm_go = LRect::new(w - MARGIN - confirm_w, btn_top, w - MARGIN, btn_top + btn_sz);
    let confirm_cancel = LRect::new(confirm_go.left - confirm_gap - confirm_w, btn_top, confirm_go.left - confirm_gap, btn_top + btn_sz);
    let hint = LRect::new(toggle_btn.right + 12, top, (confirm_cancel.left - 8).max(toggle_btn.right + 12), h);
    FooterLayout { toggle_btn, hint, confirm_cancel, confirm_go }
}

/// Power dropdown right-aligned directly below the header Power button.
pub(crate) fn power_menu_rect(w: i32, _h: i32, n: usize) -> LRect {
    let hdr = header_layout(w, false);
    let right = hdr.power_btn.right;
    let top = hdr.power_btn.bottom + 4;
    let height = n as i32 * POWER_ROW_H + 2 * POWER_MENU_PAD;
    LRect::new((right - POWER_MENU_W).max(MARGIN), top, right, top + height)
}

pub(crate) fn power_menu_row(menu: LRect, i: usize) -> LRect {
    let top = menu.top + POWER_MENU_PAD + i as i32 * POWER_ROW_H;
    LRect::new(menu.left + POWER_MENU_PAD, top, menu.right - POWER_MENU_PAD, top + POWER_ROW_H)
}

pub(crate) fn power_menu_rows(w: i32, h: i32, total: usize) -> usize {
    let top = header_layout(w, false).power_btn.bottom + 4;
    let avail = (viewport_bottom(h) - top - 2 * POWER_MENU_PAD).max(0);
    ((avail / POWER_ROW_H.max(1)).max(0) as usize).min(total)
}

/// Lays out a 4-column Metro tile grid in content-relative coordinates (y starts at 0).
/// Returns `(placed_tiles, content_height)`.
pub(crate) fn layout_tiles(w: i32, count: usize, is_pin: bool) -> (Vec<PlacedTile>, i32) {
    if count == 0 {
        return (Vec::new(), 0);
    }
    let avail_w = (w - 2 * MARGIN).max(TILE_COLS as i32);
    let col_w = ((avail_w - (TILE_COLS as i32 - 1) * TILE_GAP) / TILE_COLS as i32).max(40);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let col = (i % TILE_COLS) as i32;
        let row = (i / TILE_COLS) as i32;
        let left = MARGIN + col * (col_w + TILE_GAP);
        let top = row * (TILE_H + TILE_GAP);
        out.push(PlacedTile {
            slot: i,
            is_pin,
            index: i,
            rc: LRect::new(left, top, left + col_w, top + TILE_H),
        });
    }
    let rows = count.div_ceil(TILE_COLS) as i32;
    let content_h = rows * TILE_H + (rows - 1).max(0) * TILE_GAP + 8;
    (out, content_h)
}

/// Lays out All Apps (2-column grouped by initial letter) or Search results (1-column flat list).
/// `entries` is `(filtered_idx, bucket_label)` in display order.
pub(crate) fn layout_all_apps(w: i32, entries: &[(usize, String)], search_mode: bool) -> (Vec<AllAppsNode>, i32) {
    if entries.is_empty() {
        return (Vec::new(), 0);
    }
    let mut nodes = Vec::with_capacity(entries.len() + 16);
    let mut y = 0;
    if search_mode {
        for (slot, (fidx, _)) in entries.iter().enumerate() {
            nodes.push(AllAppsNode::App {
                filtered_idx: *fidx,
                slot,
                rc: LRect::new(MARGIN, y, w - MARGIN, y + APP_ROW_H),
            });
            y += APP_ROW_H;
        }
        return (nodes, y + 8);
    }
    let avail_w = (w - 2 * MARGIN).max(100);
    let cols = if avail_w >= 360 { ALL_APPS_COLS } else { 1 };
    let col_w = if cols == 2 { (avail_w - APP_COL_GAP) / 2 } else { avail_w };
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
                rc: LRect::new(MARGIN, y, MARGIN + LETTER_BOX, y + LETTER_BOX),
            });
            y += LETTER_BOX + 4;
            last_bucket = Some(bucket.as_str());
        }
        let left = MARGIN + col as i32 * (col_w + APP_COL_GAP);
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
        for h in [METRO_MIN_H, 460, METRO_MAX_H] {
            for search in [false, true] {
                let hdr = header_layout(METRO_W, search);
                assert!(hdr.title.left >= MARGIN && hdr.title.right < hdr.search_btn.left);
                assert!(hdr.search_btn.right < hdr.power_btn.left);
                assert_eq!(hdr.power_btn.right, METRO_W - MARGIN);
                assert_eq!(hdr.search_bar.is_some(), search);
                if let Some(sb) = hdr.search_bar {
                    assert!(sb.bottom <= viewport_top(search));
                }
                let ft = footer_layout(METRO_W, h);
                assert!(ft.toggle_btn.top >= viewport_bottom(h));
                assert!(ft.toggle_btn.bottom <= h);
                assert!(ft.confirm_cancel.right < ft.confirm_go.left);
                assert_eq!(ft.confirm_go.right, METRO_W - MARGIN);
            }
        }
    }

    #[test]
    fn tile_grid_has_four_non_overlapping_columns_within_margins() {
        let (tiles, content_h) = layout_tiles(METRO_W, 10, true);
        assert_eq!(tiles.len(), 10);
        for t in &tiles {
            assert!(t.rc.left >= MARGIN && t.rc.right <= METRO_W - MARGIN);
            assert_eq!(t.rc.bottom - t.rc.top, TILE_H);
        }
        assert!(tiles[0].rc.right + TILE_GAP == tiles[1].rc.left);
        assert_eq!(tiles[0].rc.top, tiles[3].rc.top);
        assert_eq!(tiles[4].rc.top, tiles[0].rc.bottom + TILE_GAP);
        assert!(content_h >= tiles[9].rc.bottom);
    }

    #[test]
    fn all_apps_groups_by_letter_in_two_columns_and_search_is_single_column() {
        let entries = vec![
            (0, "A".to_string()),
            (1, "A".to_string()),
            (2, "A".to_string()),
            (3, "B".to_string()),
        ];
        let (nodes, h) = layout_all_apps(METRO_W, &entries, false);
        assert!(h > 0);
        let letters: Vec<_> = nodes.iter().filter(|n| matches!(n, AllAppsNode::Letter { .. })).collect();
        assert_eq!(letters.len(), 2);
        let apps: Vec<_> = nodes.iter().filter_map(|n| match n {
            AllAppsNode::App { rc, .. } => Some(*rc),
            _ => None,
        }).collect();
        assert_eq!(apps.len(), 4);
        // First two 'A' items share a row side by side; third wraps to next row.
        assert_eq!(apps[0].top, apps[1].top);
        assert!(apps[0].right < apps[1].left);
        assert!(apps[2].top >= apps[0].bottom);
        // 'B' starts after a letter header below 'A'.
        assert!(apps[3].top > apps[2].bottom);

        let (snodes, sh) = layout_all_apps(METRO_W, &entries, true);
        assert_eq!(snodes.len(), 4);
        assert_eq!(sh, 4 * APP_ROW_H + 8);
    }

    #[test]
    fn power_menu_sits_below_power_button_and_fits_panel() {
        for h in [METRO_MIN_H, METRO_MAX_H] {
            let n = power_menu_rows(METRO_W, h, 5);
            assert_eq!(n, 5);
            let menu = power_menu_rect(METRO_W, h, n);
            let hdr = header_layout(METRO_W, false);
            assert_eq!(menu.right, hdr.power_btn.right);
            assert!(menu.top > hdr.power_btn.bottom);
            assert!(menu.bottom <= viewport_bottom(h));
            let last = power_menu_row(menu, n - 1);
            assert!(last.bottom <= menu.bottom);
        }
    }
}
