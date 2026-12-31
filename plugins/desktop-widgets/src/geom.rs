//! Pure geometry: grid cells, card sizes, snapping and clamping, in DIP converted to pixels at a given DPI.

use windows_sys::Win32::Foundation::RECT;
use winrust_common::widgets::{Size, State};

pub const CELL: f32 = 132.0;
pub const GAP: f32 = 12.0;
/// Reserved slot below the glass card for its caption.
pub const LABEL_SLOT: f32 = 22.0;
/// Margin around the card inside each window: room for the soft drop shadow.
pub const SHADOW: f32 = 10.0;
/// Distance of the grid's first cell from the work area's top-left corner.
pub const MARGIN: f32 = 12.0;
/// Corner radius in DIP: large cards are rounder than small and wide ones.
pub fn card_radius(size: Size, square: bool) -> f32 {
    if square {
        3.0
    } else if size == Size::Tall {
        25.0
    } else {
        21.0
    }
}


pub fn scale(dpi: i32) -> f32 {
    if dpi <= 0 { 1.0 } else { dpi as f32 / 96.0 }
}

pub fn card_dip(size: Size) -> (f32, f32) {
    let (c, r) = (size.cols() as f32, size.rows() as f32);
    (c * CELL + (c - 1.0) * GAP, r * CELL + (r - 1.0) * GAP)
}

pub fn shadow_px(dpi: i32) -> i32 {
    (SHADOW * scale(dpi)).round() as i32
}

pub fn label_px(dpi: i32) -> i32 {
    (LABEL_SLOT * scale(dpi)).round() as i32
}

pub fn window_px(size: Size, dpi: i32) -> (i32, i32) {
    let s = scale(dpi);
    let (cw, ch) = card_dip(size);
    (((cw + 2.0 * SHADOW) * s).round() as i32, ((ch + 2.0 * SHADOW + LABEL_SLOT) * s).round() as i32)
}

pub fn card_in_window(w: i32, h: i32, dpi: i32) -> RECT {
    let m = shadow_px(dpi);
    let label = label_px(dpi);
    RECT { left: m, top: m, right: (w - m).max(m), bottom: (h - m - label).max(m) }
}

pub fn grid_card_pos(col: i32, row: i32, dpi: i32, work: RECT) -> (i32, i32) {
    let s = scale(dpi);
    let margin = (MARGIN * s).round() as i32;
    let col_step = (CELL + GAP) * s;
    let row_step = (CELL + LABEL_SLOT) * s;
    (
        work.left + margin + (col.max(0) as f32 * col_step).round() as i32,
        work.top + margin + (row.max(0) as f32 * row_step).round() as i32,
    )
}

/// Nearest grid cell for a dragged card whose top-left is `(card_x, card_y)`; never negative.
pub fn snap(card_x: i32, card_y: i32, dpi: i32, work: RECT) -> (i32, i32) {
    let s = scale(dpi);
    let margin = (MARGIN * s).round() as i32;
    let col_step = (CELL + GAP) * s;
    let row_step = (CELL + LABEL_SLOT) * s;
    let col = ((card_x - work.left - margin) as f32 / col_step).round() as i32;
    let row = ((card_y - work.top - margin) as f32 / row_step).round() as i32;
    (col.max(0), row.max(0))
}

/// Keeps a `w` by `h` rectangle inside `work`; one larger than the work area is pinned to its top-left.
pub fn clamp(x: i32, y: i32, w: i32, h: i32, work: RECT) -> (i32, i32) {
    let max_x = (work.right - w).max(work.left);
    let min_x = work.left.min(max_x);
    let max_y = (work.bottom - h).max(work.top);
    let min_y = work.top.min(max_y);
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

/// Screen rectangle of a widget: `(window x, window y, width, height)` in physical pixels.
pub fn window_rect(state: &State, dpi: i32, work: RECT) -> (i32, i32, i32, i32) {
    let (w, h) = window_px(state.size, dpi);
    let card = card_in_window(w, h, dpi);
    let (card_w, card_h) = ((card.right - card.left).max(1), (card.bottom - card.top).max(1));
    let (cx, cy) = if state.free { (state.fx, state.fy) } else { grid_card_pos(state.col, state.row, dpi, work) };
    let (cx, cy) = clamp(cx, cy, card_w, card_h + label_px(dpi), work);
    let m = shadow_px(dpi);
    (cx - m, cy - m, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::widgets::{Cfg, Kind};

    fn card_abs(x: i32, y: i32, w: i32, h: i32, dpi: i32) -> RECT {
        let c = card_in_window(w, h, dpi);
        RECT { left: x + c.left, top: y + c.top, right: x + c.right, bottom: y + c.bottom }
    }

    #[test]
    fn card_and_window_sizes_scale_with_dpi() {
        assert_eq!(card_dip(Size::One), (132.0, 132.0));
        assert_eq!(card_dip(Size::Wide), (276.0, 132.0));
        assert_eq!(card_dip(Size::Tall), (276.0, 276.0));
        assert_eq!(window_px(Size::One, 96), (152, 174));
        assert_eq!(window_px(Size::Wide, 192), (592, 348));
        let card = card_in_window(152, 174, 96);
        assert_eq!((card.left, card.top, card.right, card.bottom), (10, 10, 142, 142));
    }

    #[test]
    fn default_layout_fits_a_768p_work_area_without_overlap() {
        let work = RECT { left: 0, top: 0, right: 1366, bottom: 728 };
        let cfg = Cfg::default();
        let mut rects = Vec::new();
        for kind in winrust_common::widgets::ALL {
            let state = cfg.get(kind);
            let (x, y, w, h) = window_rect(state, 96, work);
            let card = card_abs(x, y, w, h, 96);
            assert!(card.left >= work.left && card.top >= work.top && card.right <= work.right && card.bottom <= work.bottom, "{kind:?} leaves the work area");
            for other in &rects {
                let &(l, t, r, b) = other;
                assert!(!(card.left < r && l < card.right && card.top < b && t < card.bottom), "{kind:?} overlaps another default widget");
            }
            rects.push((card.left, card.top, card.right, card.bottom));
        }
        let _ = (Cfg::default(), Kind::Clock);
    }

    #[test]
    fn snapping_round_trips_grid_cells() {
        // Large enough for six columns and four rows (including their label slots) at 200% scaling.
        let work = RECT { left: 100, top: 50, right: 3600, bottom: 2400 };
        for dpi in [96, 120, 144, 192] {
            for col in 0..6 {
                for row in 0..4 {
                    let (cx, cy) = grid_card_pos(col, row, dpi, work);
                    assert_eq!(snap(cx, cy, dpi, work), (col, row), "dpi {dpi} cell {col},{row}");
                    let st = State { on: true, size: Size::Wide, col, row, free: false, fx: 0, fy: 0 };
                    let (wx, wy, w, h) = window_rect(&st, dpi, work);
                    let card = card_in_window(w, h, dpi);
                    assert_eq!(snap(wx + card.left, wy + card.top, dpi, work), (col, row));
                }
            }
        }
    }

    #[test]
    fn free_and_grid_rectangles_stay_inside_the_work_area() {
        let work = RECT { left: 0, top: 0, right: 1024, bottom: 728 };
        let (x, y, w, h) = window_rect(&State { on: true, size: Size::One, col: 40, row: 40, free: false, fx: 0, fy: 0 }, 96, work);
        let (cx, cy) = (x + 10, y + 10);
        assert!(cx >= 0 && cy >= 0 && cx + 132 <= 1024 && cy + 132 + 22 <= 728);
        assert_eq!((w, h), (152, 174));
        let free = State { on: true, size: Size::Wide, col: 0, row: 0, free: true, fx: 5000, fy: -300 };
        let (x, y, _, _) = window_rect(&free, 96, work);
        assert_eq!((x + 10, y + 10), (1024 - 276, 0));
        let bottom = State { on: true, size: Size::One, col: 0, row: 0, free: true, fx: 5000, fy: 5000 };
        let (_, y, w, h) = window_rect(&bottom, 96, work);
        let card = card_in_window(w, h, 96);
        let card_h = card.bottom - card.top;
        assert!(y + card.top + card_h + label_px(96) <= work.bottom);
        assert_eq!(clamp(5, 5, 2000, 2000, work), (0, 0));
    }
}
