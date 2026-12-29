//! Pure physical-pixel geometry primitives, multi-monitor `LPARAM` unpacking, and DPI snapping.
//!
//! All functions are pure and free of Win32/GDI/Direct2D dependencies.

/// Physical pixel coordinate (may be negative on monitors left of or above the primary display).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Hash)]
pub struct PhysPoint {
    pub x: i32,
    pub y: i32,
}

/// Physical pixel rectangle with half-open bounds `[left, right) x [top, bottom)`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Hash)]
pub struct PhysRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PhysRect {
    /// Horizontal extent in physical pixels (`0` if `right <= left`).
    pub const fn width(&self) -> i32 {
        let w = self.right.saturating_sub(self.left);
        if w > 0 { w } else { 0 }
    }

    /// Vertical extent in physical pixels (`0` if `bottom <= top`).
    pub const fn height(&self) -> i32 {
        let h = self.bottom.saturating_sub(self.top);
        if h > 0 { h } else { 0 }
    }

    /// Returns `true` when the rectangle has zero or negative area.
    pub const fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    /// Returns `true` if `pt` lies inside `[left, right) x [top, bottom)`.
    pub const fn contains(&self, pt: PhysPoint) -> bool {
        pt.x >= self.left && pt.x < self.right && pt.y >= self.top && pt.y < self.bottom
    }
}

/// Unpacks a signed `(x, y)` point from a Win32 mouse/hit-test `LPARAM` (`GET_X_LPARAM` / `GET_Y_LPARAM`).
///
/// Sign-extends both 16-bit halves so negative coordinates on secondary monitors
/// (left of or above the primary display) are preserved accurately.
pub const fn unpack_lparam_point(lparam: isize) -> PhysPoint {
    let raw = lparam as usize;
    let x = (raw & 0xFFFF) as u16 as i16 as i32;
    let y = ((raw >> 16) & 0xFFFF) as u16 as i16 as i32;
    PhysPoint { x, y }
}

/// Pure DIP-to-physical-pixel conversion and stroke-alignment helpers.
pub struct DpiSnap;

impl DpiSnap {
    /// Converts a window DPI value into a scale factor relative to 96 DPI (clamped to `>= 1.0`).
    pub fn scale_from_dpi(dpi: u32) -> f32 {
        dpi.max(96) as f32 / 96.0
    }

    /// Converts a DIP measurement to the nearest physical pixel integer.
    pub fn dip_to_px(dip: f32, dpi: u32) -> i32 {
        if !dip.is_finite() {
            return 0;
        }
        (dip * Self::scale_from_dpi(dpi)).round() as i32
    }

    /// Snaps a stroke width in DIPs to an integer physical pixel thickness (`>= 1.0`).
    pub fn snap_stroke_px(dip: f32, dpi: u32) -> f32 {
        let d = if dip.is_finite() { dip } else { 1.0 };
        (d * Self::scale_from_dpi(dpi)).round().max(1.0)
    }

    /// Aligns a stroke center coordinate in physical pixels:
    /// odd integer stroke widths center on `.5`, even widths sit on whole integers.
    pub fn align_stroke_coord(coord_px: f32, stroke_px: f32) -> f32 {
        let odd = (stroke_px.round().max(1.0) as i32) & 1 != 0;
        if odd {
            coord_px.floor() + 0.5
        } else {
            coord_px.round()
        }
    }

    /// Snaps a DIP rectangle to physical pixel boundaries without cumulative edge drift.
    pub fn snap_rect(x_dip: f32, y_dip: f32, w_dip: f32, h_dip: f32, dpi: u32) -> PhysRect {
        let left = Self::dip_to_px(x_dip, dpi);
        let top = Self::dip_to_px(y_dip, dpi);
        let right = Self::dip_to_px(x_dip + w_dip.max(0.0), dpi);
        let bottom = Self::dip_to_px(y_dip + h_dip.max(0.0), dpi);
        PhysRect {
            left,
            top,
            right: right.max(left),
            bottom: bottom.max(top),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_lparam(x: i16, y: i16) -> isize {
        ((x as u16 as usize) | ((y as u16 as usize) << 16)) as isize
    }

    #[test]
    fn unpack_lparam_preserves_negative_and_positive_monitor_coords() {
        for (x, y) in [(-1920i16, -1080i16), (-1, -1), (0, 0), (3840, 2160), (-2560, 1440)] {
            let pt = unpack_lparam_point(pack_lparam(x, y));
            assert_eq!(pt, PhysPoint { x: x as i32, y: y as i32 }, "({x}, {y})");
        }
    }

    #[test]
    fn snap_stroke_and_align_across_standard_dpis() {
        let cases = [
            (96u32, 1.0f32, 10.5f32),
            (120, 1.0, 10.5),
            (144, 2.0, 10.0),
            (168, 2.0, 10.0),
            (192, 2.0, 10.0),
        ];
        for (dpi, expected_stroke, expected_aligned) in cases {
            let stroke = DpiSnap::snap_stroke_px(1.0, dpi);
            assert!(stroke >= 1.0, "dpi={dpi}");
            assert_eq!(stroke, expected_stroke, "dpi={dpi}");
            assert_eq!(DpiSnap::align_stroke_coord(10.2, stroke), expected_aligned, "dpi={dpi}");
        }
        // Very thin sub-pixel strokes never collapse below 1.0 px.
        for dpi in [96u32, 120, 144, 168, 192] {
            assert!(DpiSnap::snap_stroke_px(0.1, dpi) >= 1.0, "dpi={dpi}");
        }
        // Odd 3px stroke also centers on .5.
        assert_eq!(DpiSnap::align_stroke_coord(7.8, 3.0), 7.5);
    }

    #[test]
    fn phys_rect_helpers_and_snap_rect() {
        let r = DpiSnap::snap_rect(10.0, 20.0, 100.0, 50.0, 144);
        assert_eq!(r, PhysRect { left: 15, top: 30, right: 165, bottom: 105 });
        assert_eq!(r.width(), 150);
        assert_eq!(r.height(), 75);
        assert!(!r.is_empty());
        assert!(r.contains(PhysPoint { x: 15, y: 30 }));
        assert!(!r.contains(PhysPoint { x: 165, y: 105 }));

        let empty = PhysRect { left: 10, top: 10, right: 10, bottom: 20 };
        assert!(empty.is_empty());
        assert_eq!(empty.width(), 0);
    }
}
