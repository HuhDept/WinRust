//! Windows 10 Start three-column layout geometry (logical DIPs): left rail, A-Z app list,
//! right Live Tiles panel reusing `pack_tiles` with `FlowAxis::VerticalColumns`.

use super::*;
use crate::fly::tiles_engine::{FlowAxis, pack_tiles};

/// Windows 10 Start panel layout in logical DIPs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Win10Layout {
    pub panel_w: i32,
    pub panel_h: i32,
    pub rail_rect: (i32, i32, i32, i32),
    pub apps_rect: (i32, i32, i32, i32),
    pub tiles_rect: (i32, i32, i32, i32),
}

/// Minimum panel size in DIPs.
const MIN_W: i32 = 640;
const MIN_H: i32 = 480;

/// Rail collapsed width.
const RAIL_COLLAPSED: i32 = 48;
/// Rail expanded width (overlaps, pushes content).
const RAIL_EXPANDED: i32 = 220;
/// Base app list column width.
const APPS_W: i32 = 256;
/// Rail-to-apps gap.
const GAP: i32 = 8;
/// Tiles max cross cells (6 sub-cells wide).
const MAX_CROSS_CELLS: u16 = 6;

/// Computes the three-column Win10 layout clamped to `[MIN_W x MIN_H]..[avail_w x avail_h]`.
pub fn compute_win10_layout(
    avail_w: i32,
    avail_h: i32,
    desired_w: i32,
    desired_h: i32,
    _scale: f32,
) -> Win10Layout {
    let panel_w = desired_w.clamp(MIN_W, avail_w.max(MIN_W));
    let panel_h = desired_h.clamp(MIN_H, avail_h.max(MIN_H));

    let rail_w = RAIL_COLLAPSED;
    let rail_rect = (0, 0, rail_w, panel_h);

    let apps_x = rail_w + GAP;
    let apps_w = APPS_W;
    let apps_rect = (apps_x, 0, apps_x + apps_w, panel_h);

    let tiles_x = apps_rect.2 + GAP;
    let tiles_w = (panel_w - tiles_x).max(0);
    let tiles_rect = (tiles_x, 0, tiles_x + tiles_w, panel_h);

    Win10Layout {
        panel_w,
        panel_h,
        rail_rect,
        apps_rect,
        tiles_rect,
    }
}

/// Builds placed Live Tiles inside `tiles_rect` using `FlowAxis::VerticalColumns`
/// with groups of 6 sub-cells of width (`max_cross_cells = 6`) and vertical scroll.
pub fn place_tiles(
    items: &[crate::fly::tiles_engine::TileItem],
    tiles_rect: (i32, i32, i32, i32),
    scroll_y: i32,
) -> Vec<(crate::fly::tiles_engine::PlacedTile, i32)> {
    let (_, _, ty, bh) = tiles_rect;
    let (mut placed, cw, _ch) = pack_tiles(items, FlowAxis::VerticalColumns, MAX_CROSS_CELLS);
    let mut out = Vec::with_capacity(placed.len());
    for t in placed {
        let ty_rel = t.y - scroll_y;
        out.push((t, ty_rel));
    }
    // `cw` kept for caller scroll-range computation.
    let _ = cw;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_do_not_overlap_and_respect_48_dip_rail() {
        let l = compute_win10_layout(1920, 1080, 900, 700, 1.0);
        assert_eq!(l.rail_rect, (0, 0, 48, 700));
        assert_eq!(l.apps_rect.0, 56); // rail 48 + gap 8
        assert_eq!(l.apps_rect.2, l.apps_rect.0 + 256); // 312
        assert_eq!(l.tiles_rect.0, l.apps_rect.2 + 8); // 320
        // No overlap: rail.right <= apps.left <= tiles.left.
        assert!(l.rail_rect.2 <= l.apps_rect.0);
        assert!(l.apps_rect.2 <= l.tiles_rect.0);
        assert_eq!(l.tiles_rect.2, l.panel_w);
        assert_eq!(l.tiles_rect.3, l.panel_h);
    }

    #[test]
    fn clamped_to_min_and_max() {
        let l = compute_win10_layout(600, 400, 800, 600, 1.0);
        assert_eq!(l.panel_w, 640);
        assert_eq!(l.panel_h, 480);
        let l = compute_win10_layout(1920, 1080, 800, 600, 1.0);
        assert_eq!(l.panel_w, 800);
        assert_eq!(l.panel_h, 600);
    }

    #[test]
    fn dpi_150_layout_still_no_overlap() {
        let l = compute_win10_layout(1920, 1080, 900, 700, 1.5);
        assert_eq!(l.rail_rect.2, 48); // logical DIP unchanged by scale
        assert!(l.apps_rect.0 >= l.rail_rect.2);
        assert!(l.tiles_rect.0 >= l.apps_rect.2);
    }

    #[test]
    fn pack_tiles_vertical_columns_within_tiles_rect() {
        let items: Vec<crate::fly::tiles_engine::TileItem> = (0..6)
            .map(|i| crate::fly::tiles_engine::TileItem {
                id: i.to_string(),
                label: format!("t{i}"),
                size: crate::fly::tiles_engine::TileSize::Small,
                group: 0,
                accent_rgb: 0,
            })
            .collect();
        let l = compute_win10_layout(1920, 1080, 900, 700, 1.0);
        let placed = place_tiles(&items, l.tiles_rect, 0);
        assert_eq!(placed.len(), 6);
        for (t, _) in &placed {
            assert!(t.x >= l.tiles_rect.0 - l.tiles_rect.0); // content-relative, >=0
            assert!(t.x + t.w <= l.tiles_rect.2 - l.tiles_rect.0);
            assert!(t.y + t.h <= l.tiles_rect.3 - l.tiles_rect.1);
        }
    }
}

