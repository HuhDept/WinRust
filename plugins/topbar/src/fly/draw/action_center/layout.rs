//! Action Center panel geometry for Windows 10 (`396 DIP` wide).
//! Pure layout math, host-tested without Windows.

use super::*;

/// Width of the Action Center panel in logical DIP: the fixed Windows 10 width.
pub const ACTION_CENTER_WIDTH_DIP: i32 = 396;

/// Which edge of the screen the `topbar` is docked on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarDockSide {
    Bottom,
    Top,
    Left,
    Right,
}

/// Computed rect of the Action Center panel.
pub struct ActionCenterRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub notif_h: i32,
    pub quick_h: i32,
}

/// Height of one Quick Actions row (4 tiles) in logical DIP.
const QUICK_ROW_H: i32 = 72;
/// Tile height in logical DIP.
const QUICK_TILE_H: i32 = 64;
/// Gap between tiles in logical DIP.
const QUICK_GAP: i32 = 4;
/// Columns in the expanded Quick Actions grid.
const QUICK_COLS: usize = 4;
/// Share of the panel height reserved for notifications (rest is Quick Actions).
const NOTIF_SHARE: f32 = 0.55;

/// Computes the Action Center panel rect and its internal split heights.
///
/// `work_rect` is `(x, y, w, h)` of the active monitor work area.
/// `bar_thickness_px` is the topbar thickness (used only on Right to avoid overlap).
/// `scale` is the monitor DPI scale (applied to DIP→px gaps where needed).
pub fn compute_action_center_rect(
    work_rect: (i32, i32, i32, i32),
    bar_side: BarDockSide,
    bar_thickness_px: i32,
    quick_expanded: bool,
    quick_tile_count: usize,
    _scale: f32,
) -> ActionCenterRect {
    let (wx, wy, ww, wh) = work_rect;
    let panel_w = ACTION_CENTER_WIDTH_DIP;
    let panel_h = wh; // full height of the work area

    // Horizontal docking: avoid overlapping `topbar` on the Right side.
    let x = match bar_side {
        BarDockSide::Right => (wx + ww - panel_w - bar_thickness_px).max(wx),
        BarDockSide::Bottom | BarDockSide::Top | BarDockSide::Left => wx + ww - panel_w,
    };
    let y = match bar_side {
        BarDockSide::Right => wy,
        _ => wy,
    };

    // Vertical split: notifications on top, collapsible Quick Actions grid below.
    let notif_h = (panel_h as f32 * NOTIF_SHARE) as i32;
    let quick_h = if quick_expanded {
        // N rows of 4 tiles + brightness slider at the bottom.
        let rows = quick_tile_count.div_ceil(QUICK_COLS).max(1);
        (rows as i32 * QUICK_ROW_H + sc(24)).min(panel_h - notif_h)
    } else {
        // One collapsed row (max 4 tiles).
        QUICK_ROW_H.min(panel_h - notif_h)
    };

    ActionCenterRect {
        x,
        y,
        w: panel_w,
        h: panel_h,
        notif_h,
        quick_h,
    }
}

/// Rects for the Quick Actions tiles inside `area` `(x, y, w, h)`.
/// 4 columns, gap 4 DIP, 64 DIP height per tile. Collapsed shows max 4 tiles (1 row).
pub fn quick_action_tile_rects(
    area: (i32, i32, i32, i32),
    count: usize,
    expanded: bool,
    _scale: f32,
) -> Vec<(i32, i32, i32, i32)> {
    let (ax, ay, aw, _ah) = area;
    let tile_h = QUICK_TILE_H;
    let tile_w = ((aw as f32 - (QUICK_COLS as i32 + 1) as f32 * QUICK_GAP as f32) / QUICK_COLS as f32) as i32;

    let _rows = if expanded {
        count.div_ceil(QUICK_COLS)
    } else {
        1usize.min(count.div_ceil(QUICK_COLS))
    };
    let show = if expanded { count } else { count.min(QUICK_COLS) };

    let mut out = Vec::with_capacity(show);
    for i in 0..show {
        let row = i / QUICK_COLS;
        let col = i % QUICK_COLS;
        if !expanded && row >= 1 { break; }
        let x = ax + QUICK_GAP + col as i32 * (tile_w + QUICK_GAP);
        let y = ay + QUICK_GAP + row as i32 * (tile_h + QUICK_GAP);
        out.push((x, y, tile_w, tile_h));
    }
    out
}
