//! Layout and styles for `QuickPanelKind::ClassicCompact`:
//! dedicated compact flyouts for volume, network, clock/calendar with XP bevel,
//! Win7 Aero, and Win8 flat finishes. Pure, host-testable.

use super::*;
use winrust_common::style::Pal;

/// Classic compact quick panel styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassicKind {
    /// Windows XP style: raised bevel edges, gradient captions.
    XpBevel,
    /// Windows 7 style: Aero glass, subtle glow.
    Win7Aero,
    /// Windows 8 style: flat, solid blocks, sharp corners.
    Win8Flat,
}

/// Header height of a classic compact flyout in logical DIP.
pub const CLASSIC_HEAD_H: i32 = 30;
/// Inner padding in logical DIP.
pub const CLASSIC_PAD: i32 = 8;
/// Border width in logical DIP.
pub const CLASSIC_BORDER: i32 = 1;

/// Header rect of a classic compact flyout of width `w`.
pub fn classic_head_rect(w: i32) -> RECT {
    RECT { left: 0, top: 0, right: w, bottom: CLASSIC_HEAD_H }
}

/// Client content rect below the header of a classic compact flyout of size `(w, h)`.
pub fn classic_content_rect(w: i32, h: i32) -> RECT {
    RECT {
        left: CLASSIC_PAD,
        top: CLASSIC_HEAD_H + CLASSIC_PAD,
        right: w - CLASSIC_PAD,
        bottom: h - CLASSIC_PAD,
    }
}

/// Border color for a classic kind on the given palette.
pub fn classic_border(kind: ClassicKind, pal: &Pal) -> u32 {
    match kind {
        ClassicKind::XpBevel => mix(pal.bg, pal.text, 0.25),
        ClassicKind::Win7Aero => mix(pal.accent, pal.text, 0.35),
        ClassicKind::Win8Flat => pal.text,
    }
}

/// Fill color for a classic kind header on the given palette.
pub fn classic_head_fill(kind: ClassicKind, pal: &Pal) -> u32 {
    match kind {
        ClassicKind::XpBevel => mix(pal.bg, pal.accent, 0.15),
        ClassicKind::Win7Aero => mix(pal.bg, pal.accent, 0.25),
        ClassicKind::Win8Flat => pal.bg,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::Pal;

    fn pal() -> Pal {
        Pal { bg: 0xFF_1F_1F_1F, line: 0xFF_33_33_33, hover: 0xFF_2A_2A_2A, active: 0xFF_3A_3A_3A, accent: 0xFF_00_78_D7, text: 0xFF_FF_FF_FF, dim: 0xFF_88_88_88 }
    }

    #[test]
    fn classic_head_rect_height_and_width() {
        let h = classic_head_rect(200);
        assert_eq!(h.bottom - h.top, CLASSIC_HEAD_H);
        assert_eq!(h.right - h.left, 200);
        assert_eq!(h.top, 0);
    }

    #[test]
    fn classic_content_rect_is_below_header_with_padding() {
        let c = classic_content_rect(200, 300);
        assert_eq!(c.top, CLASSIC_HEAD_H + CLASSIC_PAD);
        assert_eq!(c.left, CLASSIC_PAD);
        assert_eq!(c.right, 200 - CLASSIC_PAD);
        assert_eq!(c.bottom, 300 - CLASSIC_PAD);
    }

    #[test]
    fn classic_border_and_head_fill_differ_by_kind() {
        let pal = pal();
        let xb = classic_border(ClassicKind::XpBevel, &pal);
        let wb = classic_border(ClassicKind::Win7Aero, &pal);
        let fb = classic_border(ClassicKind::Win8Flat, &pal);
        assert_ne!(xb, wb);
        assert_ne!(wb, fb);
        assert_eq!(fb, pal.text);
        let xh = classic_head_fill(ClassicKind::XpBevel, &pal);
        let wh = classic_head_fill(ClassicKind::Win7Aero, &pal);
        let fh = classic_head_fill(ClassicKind::Win8Flat, &pal);
        assert_ne!(xh, wh);
        assert_eq!(fh, pal.bg);
    }
}
