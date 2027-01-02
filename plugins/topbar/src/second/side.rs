//! Secondary bar end-group sizing and hit testing (widgets, tray cells, system status, clock).

use crate::*;
use super::CHEV;

/// The right group of a bar: the widgets (`widgets_w` px), the tray (the chevron, then `icons` cells `cell` px wide) and the
/// clock (`clock_w` px), each hidden by its setting (topbar-second-no-widgets.txt, -no-tray.txt, -no-clock.txt). Plain numbers in this bar's
/// pixels, so the slots, the hit test, the paint and the tray's icon rectangles all place it the same way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::second) struct Side {
    pub(in crate::second) system: i32,
    pub(in crate::second) grid: Option<tray::Rows>,
    pub(in crate::second) footer_h: i32,
    pub(in crate::second) tray: bool,
    pub(in crate::second) clock: bool,
    pub(in crate::second) icons: usize, // the tray icons shown: 0 with the tray hidden
    pub(in crate::second) clock_w: i32, // 0 with the clock hidden: the tray then meets the bar's right edge
    pub(in crate::second) cell: i32,
    pub(in crate::second) widgets_w: i32, // 0 without widgets
}

impl Side {
    pub(in crate::second) fn new(tray: bool, clock: bool, icons: usize, clock_w: i32, cell: i32) -> Side {
        Side { system: 0, grid: None, footer_h: 0, tray, clock, icons: if tray { icons } else { 0 }, clock_w: if clock { clock_w.max(0) } else { 0 }, cell: cell.max(1), widgets_w: 0 }
    }

    pub(in crate::second) fn with_widgets(self, widgets_w: i32) -> Side {
        Side { widgets_w: widgets_w.max(0), ..self }
    }

    /// The room the row of buttons leaves free on the right: the clock, the chevron, the icons shown and the widgets, 0 with all hidden.
    pub(in crate::second) fn width(&self) -> i32 {
        if self.footer_h > 0 { return self.footer_h; }
        self.widgets_w + self.clock_w + self.system + if self.tray { self.grid.map_or((self.icons as i32 + 1) * self.cell, tray::Rows::height) } else { 0 }
    }

    pub(in crate::second) fn system_span(&self, axis: i32) -> (i32, i32) {
        let end = axis - self.clock_w;
        (end - self.system, end)
    }

    /// Left edge of tray cell `k` (the chevron is the leftmost, k = 0) on a bar `width` wide.
    pub(in crate::second) fn tray_x(&self, width: i32, k: usize) -> i32 {
        if let Some(g) = self.grid { return g.bounds(self.system_span(width).0 - g.height(), k).top; }
        width - self.clock_w - (self.icons as i32 + 1 - k as i32) * self.cell
    }

    /// Left edge of the widgets, the leftmost of the group.
    pub(in crate::second) fn widgets_x(&self, width: i32) -> i32 {
        width - self.width()
    }

    /// CLOCK, CHEV or TAPP + the icon's place at `x` on a bar `width` wide, NONE on the widgets and right of the last cell when no clock follows,
    /// None left of the group (all of the bar when nothing is shown there): the buttons' side.
    pub(in crate::second) fn hit(&self, width: i32, x: i32) -> Option<i32> {
        if self.footer_h > 0 {
            return None; // vertical footer owns hit-testing for this bar's end group
        }
        if self.clock && x >= width - self.clock_w {
            return Some(CLOCK);
        }
        if !self.tray || x < self.tray_x(width, 0) {
            return (self.widgets_w > 0 && x >= self.widgets_x(width)).then_some(NONE); // a widget is no button
        }
        Some(match ((x - self.tray_x(width, 0)) / self.cell) as usize {
            0 => CHEV,
            k if k <= self.icons => TAPP + k as i32 - 1,
            _ => NONE,
        })
    }
}
