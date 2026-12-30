//! Windows 10 Start hybrid flyout: public re-exports, rail expansion state,
//! and pure hit-testing.
//! Files: `rail.rs`, `layout.rs`, `paint.rs`.

use super::*;
use crate::fly::tiles_engine::{pack_tiles, FlowAxis, PlacedTile, TileItem};

pub mod layout;
pub mod paint;
pub mod rail;

pub use layout::{compute_win10_layout, place_tiles, Win10Layout};
pub use paint::{paint_win10_panel, WIN10_DARK_BG, WIN10_LIGHT_BG};
pub use rail::{rail_item_rects, RailItem, RAIL_COLLAPSED_DIP, RAIL_EXPANDED_DIP};

/// Hit-test result for the Win10 Start panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Win10Hit {
    Rail(RailItem),
    AppRow(usize),
    Tile(usize),
    None,
}

/// Whether the left rail is expanded (220 DIP) or collapsed (48 DIP).
static RAIL_EXPANDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn rail_expanded() -> bool {
    RAIL_EXPANDED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_rail_expanded(v: bool) {
    RAIL_EXPANDED.store(v, std::sync::atomic::Ordering::Relaxed);
}

/// Pure hit-test: which Win10 element (if any) is at panel point `(x, y)` in DIPs.
pub fn win10_hit(
    layout: &Win10Layout,
    rail_items: &[(RailItem, (i32, i32, i32, i32))],
    apps_count: usize,
    app_row_h: i32,
    tiles: &[PlacedTile],
    scroll_y: i32,
    x: i32,
    y: i32,
) -> Win10Hit {
    let (rx, ry, rw, rh) = layout.rail_rect;
    if x >= rx && x < rx + rw && y >= ry && y < ry + rh {
        for (item, (lx, ly, lw, lh)) in rail_items {
            if x >= *lx && x < *lx + *lw && y >= *ly && y < *ly + *lh {
                return Win10Hit::Rail(*item);
            }
        }
    }
    let (ax, ay, aw, ah) = layout.apps_rect;
    if x >= ax && x < ax + aw && y >= ay && y < ay + ah {
        let idx = ((y - ay) / app_row_h.max(1)) as usize;
        if idx < apps_count {
            return Win10Hit::AppRow(idx);
        }
    }
    let (tx, ty, tw, th) = layout.tiles_rect;
    if x >= tx && x < tx + tw && y >= ty && y < ty + th {
        let yy = y + scroll_y;
        for (i, t) in tiles.iter().enumerate() {
            let ry2 = ty + t.y;
            if x >= tx + t.x && x < tx + t.x + t.w && yy >= ry2 && yy < ry2 + t.h {
                return Win10Hit::Tile(i);
            }
        }
    }
    Win10Hit::None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fly::tiles_engine::TileSize;

    #[test]
    fn layout_100_percent_dpi_no_overlap() {
        let l = compute_win10_layout(1920, 1080, 900, 700, 1.0);
        assert_eq!(l.rail_rect, (0, 0, 48, 700));
        assert_eq!(l.apps_rect, (56, 0, 312, 700));
        assert_eq!(l.tiles_rect, (320, 0, 900, 700));
        assert!(l.rail_rect.2 <= l.apps_rect.0);
        assert!(l.apps_rect.2 <= l.tiles_rect.0);
        assert!(l.tiles_rect.2 <= l.panel_w);
        assert_eq!(l.panel_h, 700);
    }

    #[test]
    fn clamps_to_min_and_max() {
        let l = compute_win10_layout(600, 400, 800, 600, 1.0);
        assert_eq!(l.panel_w, 640);
        assert_eq!(l.panel_h, 480);
    }

    #[test]
    fn pack_tiles_vertical_columns_in_tiles_rect() {
        let items: Vec<TileItem> = (0..6)
            .map(|i| TileItem { id: i.to_string(), label: format!("t{i}"), size: TileSize::Small, group: 0, accent_rgb: 0 })
            .collect();
        let l = compute_win10_layout(1920, 1080, 900, 700, 1.0);
        let (placed, cw, ch) = pack_tiles(&items, FlowAxis::VerticalColumns, 6);
        assert_eq!(placed.len(), 6);
        assert!(cw > 0 && ch > 0);
        for t in &placed {
            assert!(t.x + t.w <= l.tiles_rect.2 - l.tiles_rect.0);
        }
    }

    #[test]
    fn win10_hit_rail_app_tile() {
        let l = compute_win10_layout(1920, 1080, 900, 700, 1.0);
        let rects = rail_item_rects(48, 700, 1.0);
        let items: Vec<TileItem> = (0..4).map(|i| TileItem { id: i.to_string(), label: format!("t{i}"), size: TileSize::Small, group: 0, accent_rgb: 0 }).collect();
        let (tiles, _, _) = pack_tiles(&items, FlowAxis::VerticalColumns, 6);
        assert!(matches!(win10_hit(&l, &rects, 0, 32, &tiles, 0, 24, 40), Win10Hit::Rail(RailItem::Hamburger)));
        assert!(matches!(win10_hit(&l, &rects, 5, 32, &tiles, 0, 100, 100), Win10Hit::AppRow(3)));
        assert!(matches!(win10_hit(&l, &rects, 0, 32, &tiles, 0, 999, 999), Win10Hit::None));
    }
}
