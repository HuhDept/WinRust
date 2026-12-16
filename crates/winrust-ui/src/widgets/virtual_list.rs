//! O(1) virtual list: only the visible rows are laid out and painted.
//!
//! The list stores the first visible row (`top`), the selected row and the viewport; every
//! operation is arithmetic on those three numbers — no per-item allocation, no iterator over
//! hidden rows. `paint` hands each visible row's device rectangle to the caller's closure, so
//! the control stays renderer-agnostic and testable without a window.

use crate::dpi::{DpiScale, LogicalPx, PhysicalPx};
use crate::widgets::{PtP, RectP};

/// How many rows one wheel notch (`WHEEL_DELTA = 120`) scrolls.
const ROWS_PER_NOTCH: i32 = 3;

#[derive(Clone, Debug)]
pub struct VirtualList {
    count: usize,
    row_h: LogicalPx,
    gap: LogicalPx,
    top: usize,
    selected: Option<usize>,
    viewport: PhysicalPx,
    scale: DpiScale,
}

impl VirtualList {
    /// A list of `count` rows, each `row_h` logical pixels tall.
    pub fn new(count: usize, row_h: f32) -> VirtualList {
        VirtualList {
            count,
            row_h: LogicalPx(row_h.max(1.0)),
            gap: LogicalPx(0.0),
            top: 0,
            selected: None,
            viewport: PhysicalPx(0),
            scale: DpiScale::STANDARD,
        }
    }
    pub fn with_gap(mut self, gap: f32) -> VirtualList {
        self.gap = LogicalPx(gap.max(0.0));
        self
    }

    /// Set the item count (data changed). Clamps `top` and the selection into range.
    pub fn set_count(&mut self, count: usize) {
        self.count = count;
        if self.count == 0 {
            self.top = 0;
            self.selected = None;
            return;
        }
        self.top = self.top.min(self.count - 1);
        if let Some(sel) = self.selected.filter(|sel| *sel >= self.count) {
            let _ = sel;
            self.selected = Some(self.count - 1);
        }
    }
    pub fn count(&self) -> usize {
        self.count
    }

    /// The viewport the list paints into (device pixels) and its scale. Must be called before
    /// `visible_range`/`paint`; on resize/DPI change call again.
    pub fn set_viewport(&mut self, viewport: PhysicalPx, scale: DpiScale) {
        self.viewport = viewport;
        self.scale = scale;
        self.clamp_top();
    }

    fn row_pitch_px(&self) -> i32 {
        self.scale.to_physical(self.row_h + self.gap).0.max(1)
    }

    fn visible_rows(&self) -> usize {
        if self.count == 0 {
            return 0;
        }
        let pitch = self.row_pitch_px();
        // + gap so a partially visible last row still counts
        (((self.viewport.0 as f32) / pitch as f32).ceil() as usize).max(1)
    }

    fn clamp_top(&mut self) {
        let visible = self.visible_rows().max(1);
        let max_top = self.count.saturating_sub(visible);
        self.top = self.top.min(max_top);
    }

    /// First visible row .. one past the last visible row. O(1).
    pub fn visible_range(&self) -> std::ops::Range<usize> {
        let visible = self.visible_rows();
        self.top..(self.top + visible).min(self.count)
    }

    /// Paint every visible row: `paint(index, row_rect)` with the device rect of that row.
    /// Rows outside the viewport are never touched — that is the point of the list.
    pub fn paint<F: FnMut(usize, RectP)>(&self, origin: PtP, width: i32, mut paint_row: F) {
        let pitch = self.row_pitch_px();
        let height = self.scale.to_physical(self.row_h).0;
        for (i, index) in self.visible_range().enumerate() {
            let top = origin.y + (i as i32) * pitch;
            paint_row(
                index,
                RectP {
                    left: origin.x,
                    top,
                    right: origin.x + width,
                    bottom: top + height,
                },
            );
        }
    }

    /// `delta` is the raw `WM_MOUSEWHEEL` delta (positive = towards the top of the list).
    pub fn on_wheel(&mut self, delta: i32) {
        let notches = delta / 120;
        self.scroll_rows(-(notches * ROWS_PER_NOTCH));
    }

    /// Scroll by `rows` (positive = further down the list).
    pub fn scroll_rows(&mut self, rows: i32) {
        let new_top = self.top as i64 + rows as i64;
        self.top = new_top.clamp(0, self.count.saturating_sub(1) as i64) as usize;
        self.clamp_top();
    }

    /// Move the selection `delta` rows (positive = down), clamped to the data.
    pub fn move_selection(&mut self, delta: i32) {
        if self.count == 0 {
            self.selected = None;
            return;
        }
        let current = self.selected.unwrap_or(0);
        let next = (current as i64 + delta as i64).clamp(0, self.count as i64 - 1) as usize;
        self.selected = Some(next);
        self.ensure_visible();
    }

    pub fn set_selected(&mut self, index: Option<usize>) {
        self.selected = index.map(|i| i.min(self.count.saturating_sub(1)));
        self.ensure_visible();
    }
    pub fn selection(&self) -> Option<usize> {
        self.selected
    }

    /// The row index under a device `y` (inside the list's client area), if any.
    pub fn index_at_y(&self, y: PhysicalPx, origin_y: PhysicalPx) -> Option<usize> {
        let pitch = self.row_pitch_px();
        if pitch <= 0 || y.0 < origin_y.0 {
            return None;
        }
        let offset = (y.0 - origin_y.0) as usize;
        let index = self.top + offset / pitch as usize;
        if index < self.count && index < self.visible_range().end {
            Some(index)
        } else {
            None
        }
    }

    /// Shift `top` so the selection is on screen (called after every selection move).
    pub fn ensure_visible(&mut self) {
        let Some(sel) = self.selected else { return };
        let visible = self.visible_rows().max(1);
        if sel < self.top {
            self.top = sel;
        } else if sel >= self.top + visible {
            self.top = sel + 1 - visible;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(count: usize) -> VirtualList {
        let mut l = VirtualList::new(count, 32.0); // 32 logical rows
        l.set_viewport(PhysicalPx(320), DpiScale::STANDARD); // 10 rows exactly
        l
    }

    #[test]
    fn visible_range_is_arithmetic() {
        let l = list(100);
        assert_eq!(l.visible_range(), 0..10);
        let mut l = list(100);
        l.scroll_rows(5);
        assert_eq!(l.visible_range(), 5..15);
        let l = list(7); // fewer rows than fit
        assert_eq!(l.visible_range(), 0..7);
        let l = list(0);
        assert_eq!(l.visible_range(), 0..0);
    }

    #[test]
    fn wheel_scrolls_both_ways() {
        let mut l = list(100);
        l.on_wheel(-120); // one notch down
        assert_eq!(l.visible_range().start, 3);
        l.on_wheel(120 * 2);
        assert_eq!(l.visible_range().start, 0); // clamped at the top
        l.on_wheel(-120 * 100);
        let range = l.visible_range();
        assert_eq!(range.end, 100); // bottom
        assert_eq!(range.start, 90);
    }

    #[test]
    fn move_selection_clamps_and_ensures_visible() {
        let mut l = list(100);
        l.move_selection(1);
        assert_eq!(l.selection(), Some(1));
        l.move_selection(-10);
        assert_eq!(l.selection(), Some(0));
        l.move_selection(1000);
        assert_eq!(l.selection(), Some(99));
        assert_eq!(l.visible_range().end, 100);
        l.move_selection(-1000);
        assert_eq!(l.selection(), Some(0));
        assert_eq!(l.visible_range().start, 0);
    }

    #[test]
    fn index_at_y_maps_rows() {
        let mut l = list(100);
        let origin = PhysicalPx(50);
        assert_eq!(l.index_at_y(PhysicalPx(50), origin), Some(0));
        assert_eq!(l.index_at_y(PhysicalPx(50 + 32 * 4 + 10), origin), Some(4));
        assert_eq!(l.index_at_y(PhysicalPx(49), origin), None);
        assert_eq!(l.index_at_y(PhysicalPx(50 + 32 * 10 * 20), origin), None); // beyond data
        l.scroll_rows(3);
        assert_eq!(l.index_at_y(PhysicalPx(50), origin), Some(3));
    }

    #[test]
    fn ensure_visible_follows_selection() {
        let mut l = list(100);
        l.set_selected(Some(25));
        assert_eq!(l.visible_range().start, 16); // 25 >= 0 + 10 -> top = 16
        l.set_selected(Some(2));
        assert_eq!(l.visible_range().start, 2);
        l.set_selected(Some(999));
        assert_eq!(l.selection(), Some(99));
    }

    #[test]
    fn paint_touches_only_visible_rows() {
        let mut l = list(1000);
        l.scroll_rows(10);
        let mut painted = Vec::new();
        l.paint(PtP { x: 0, y: 0 }, 200, |index, _rect| painted.push(index));
        assert_eq!(painted.len(), 10);
        assert_eq!(painted.first().copied(), Some(10));
        assert_eq!(painted.last().copied(), Some(19));
    }

    #[test]
    fn dpi_scales_viewport() {
        let mut l = VirtualList::new(100, 32.0);
        l.set_viewport(PhysicalPx(320), DpiScale::new(192)); // 2x: 5 rows
        assert_eq!(l.visible_range(), 0..5);
    }
}
