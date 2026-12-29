//! Pixel-snapped vector geometry for window chrome and control glyphs.
//!
//! Draws crisp icons without depending on `Segoe Fluent Icons` or `Segoe UI Variable`,
//! preventing missing-glyph boxes (`□`) on Windows 10 LTSC and classic presets.

/// Window chrome and common UI control glyphs rendered as vector primitives.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ChromeGlyph {
    Minimize,
    Maximize,
    Restore,
    Close,
    Check,
    ChevronDown,
    ChevronRight,
    ChevronUp,
    XpJewelMin,
    XpJewelMax,
    XpJewelClose,
    Win7CapsuleMin,
    Win7CapsuleMax,
    Win7CapsuleClose,
}

/// Pure pixel-space vector primitive ready for Direct2D or GDI+ rasterization.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GlyphPrimitive {
    Line { x0: f32, y0: f32, x1: f32, y1: f32, stroke_px: f32 },
    RectStroke { x: f32, y: f32, w: f32, h: f32, stroke_px: f32 },
    RectFill { x: f32, y: f32, w: f32, h: f32 },
}

/// Snaps a stroke thickness in DIPs to an integer pixel width (`>= 1.0`).
pub fn snap_stroke_px(dip: f32, dpi_scale: f32) -> f32 {
    let d = if dip.is_finite() { dip } else { 1.0 };
    let s = if dpi_scale.is_finite() && dpi_scale > 0.0 { dpi_scale } else { 1.0 };
    (d * s).round().max(1.0)
}

/// Aligns a stroke center coordinate in physical pixels: odd integer widths sit on `.5`,
/// even integer widths sit on whole integers.
pub fn align_stroke_coord(coord_px: f32, stroke_px: f32) -> f32 {
    let odd = (stroke_px.round().max(1.0) as i32) & 1 != 0;
    if odd {
        coord_px.floor() + 0.5
    } else {
        coord_px.round()
    }
}

fn line(x0: f32, y0: f32, x1: f32, y1: f32, stroke_px: f32) -> GlyphPrimitive {
    GlyphPrimitive::Line { x0, y0, x1, y1, stroke_px }
}

fn clamp_box(v: f32, limit: f32) -> f32 {
    v.clamp(0.0, limit)
}

/// Builds pixel-snapped vector primitives for `glyph` centered inside `(box_w_dip, box_h_dip)`.
pub fn build_chrome_glyph(
    glyph: ChromeGlyph,
    box_w_dip: f32,
    box_h_dip: f32,
    dpi_scale: f32,
) -> Vec<GlyphPrimitive> {
    let dpi = if dpi_scale.is_finite() && dpi_scale > 0.0 { dpi_scale } else { 1.0 };
    let bw = (box_w_dip.max(2.0) * dpi).round().max(2.0);
    let bh = (box_h_dip.max(2.0) * dpi).round().max(2.0);
    let stroke = snap_stroke_px(1.0, dpi);
    let bold = snap_stroke_px(2.0, dpi);

    // Glyph square fits comfortably inside the target box with at least 1 px margin when possible.
    let target = (10.0 * dpi).round();
    let max_span = (bw.min(bh) - 2.0 * stroke).max(1.0);
    let span = target.min(max_span).max(1.0);
    let half = span * 0.5;
    let cx = bw * 0.5;
    let cy = bh * 0.5;

    let left = clamp_box(align_stroke_coord(cx - half, stroke), bw);
    let right = clamp_box(align_stroke_coord(cx + half, stroke), bw);
    let top = clamp_box(align_stroke_coord(cy - half, stroke), bh);
    let bottom = clamp_box(align_stroke_coord(cy + half, stroke), bh);
    let mid_y = clamp_box(align_stroke_coord(cy, stroke), bh);
    let mid_x = clamp_box(align_stroke_coord(cx, stroke), bw);

    match glyph {
        ChromeGlyph::Minimize => vec![line(left, mid_y, right, mid_y, stroke)],
        ChromeGlyph::Maximize => {
            let w = (right - left).max(1.0).min(bw - left);
            let h = (bottom - top).max(1.0).min(bh - top);
            vec![GlyphPrimitive::RectStroke { x: left, y: top, w, h, stroke_px: stroke }]
        }
        ChromeGlyph::Restore => {
            let off = (2.0 * dpi).round().max(1.0).min((span * 0.35).floor().max(1.0));
            let f_top = clamp_box(align_stroke_coord(top + off, stroke), bh);
            let f_right = clamp_box(align_stroke_coord(right - off, stroke), bw);
            let b_left = clamp_box(align_stroke_coord(left + off, stroke), bw);
            let b_bottom = clamp_box(align_stroke_coord(bottom - off, stroke), bh);
            let fw = (f_right - left).max(1.0).min(bw - left);
            let fh = (bottom - f_top).max(1.0).min(bh - f_top);
            vec![
                GlyphPrimitive::RectStroke { x: left, y: f_top, w: fw, h: fh, stroke_px: stroke },
                line(b_left, top, right, top, stroke),
                line(right, top, right, b_bottom, stroke),
            ]
        }
        ChromeGlyph::Close => vec![
            line(left, top, right, bottom, stroke),
            line(right, top, left, bottom, stroke),
        ],
        ChromeGlyph::Check => {
            let px1 = clamp_box(align_stroke_coord(cx - half * 0.2, stroke), bw);
            let py0 = clamp_box(align_stroke_coord(cy + half * 0.05, stroke), bh);
            let py1 = clamp_box(align_stroke_coord(cy + half * 0.65, stroke), bh);
            let py2 = clamp_box(align_stroke_coord(cy - half * 0.65, stroke), bh);
            vec![
                line(left, py0, px1, py1, stroke),
                line(px1, py1, right, py2, stroke),
            ]
        }
        ChromeGlyph::ChevronDown => {
            let y0 = clamp_box(align_stroke_coord(cy - half * 0.35, stroke), bh);
            let y1 = clamp_box(align_stroke_coord(cy + half * 0.35, stroke), bh);
            vec![
                line(left, y0, mid_x, y1, stroke),
                line(mid_x, y1, right, y0, stroke),
            ]
        }
        ChromeGlyph::ChevronUp => {
            let y0 = clamp_box(align_stroke_coord(cy + half * 0.35, stroke), bh);
            let y1 = clamp_box(align_stroke_coord(cy - half * 0.35, stroke), bh);
            vec![
                line(left, y0, mid_x, y1, stroke),
                line(mid_x, y1, right, y0, stroke),
            ]
        }
        ChromeGlyph::ChevronRight => {
            let x0 = clamp_box(align_stroke_coord(cx - half * 0.35, stroke), bw);
            let x1 = clamp_box(align_stroke_coord(cx + half * 0.35, stroke), bw);
            vec![
                line(x0, top, x1, mid_y, stroke),
                line(x1, mid_y, x0, bottom, stroke),
            ]
        }
        ChromeGlyph::XpJewelMin => {
            let w = (span * 0.75).round().max(1.0).min(bw);
            let h = bold.min(bh);
            let x = clamp_box((cx - w * 0.5).floor(), bw - w);
            let y = clamp_box((bottom - h).floor(), bh - h);
            vec![GlyphPrimitive::RectFill { x, y, w, h }]
        }
        ChromeGlyph::XpJewelMax => {
            let w = (right - left).max(1.0).min(bw - left);
            let h = (bottom - top).max(1.0).min(bh - top);
            let bar_h = bold.min(h);
            vec![
                GlyphPrimitive::RectStroke { x: left, y: top, w, h, stroke_px: stroke },
                GlyphPrimitive::RectFill { x: left.floor(), y: top.floor(), w, h: bar_h },
            ]
        }
        ChromeGlyph::XpJewelClose => vec![
            line(left, top, right, bottom, bold),
            line(right, top, left, bottom, bold),
        ],
        ChromeGlyph::Win7CapsuleMin => {
            let w = (span * 0.85).round().max(1.0).min(bw);
            let h = bold.min(bh);
            let x = clamp_box((cx - w * 0.5).floor(), bw - w);
            let y = clamp_box((bottom - h).floor(), bh - h);
            vec![GlyphPrimitive::RectFill { x, y, w, h }]
        }
        ChromeGlyph::Win7CapsuleMax => {
            let w = (right - left).max(1.0).min(bw - left);
            let h = (bottom - top).max(1.0).min(bh - top);
            let bar_h = bold.min(h);
            vec![
                GlyphPrimitive::RectStroke { x: left, y: top, w, h, stroke_px: stroke },
                GlyphPrimitive::RectFill { x: left.floor(), y: top.floor(), w, h: bar_h },
            ]
        }
        ChromeGlyph::Win7CapsuleClose => vec![
            line(left, top, right, bottom, bold),
            line(right, top, left, bottom, bold),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_GLYPHS: [ChromeGlyph; 14] = [
        ChromeGlyph::Minimize,
        ChromeGlyph::Maximize,
        ChromeGlyph::Restore,
        ChromeGlyph::Close,
        ChromeGlyph::Check,
        ChromeGlyph::ChevronDown,
        ChromeGlyph::ChevronRight,
        ChromeGlyph::ChevronUp,
        ChromeGlyph::XpJewelMin,
        ChromeGlyph::XpJewelMax,
        ChromeGlyph::XpJewelClose,
        ChromeGlyph::Win7CapsuleMin,
        ChromeGlyph::Win7CapsuleMax,
        ChromeGlyph::Win7CapsuleClose,
    ];

    #[test]
    fn all_glyphs_produce_valid_in_bounds_primitives_across_dpi_scales() {
        let scales = [1.0_f32, 1.25, 1.5, 1.75, 2.0];
        let (box_w, box_h) = (24.0_f32, 20.0_f32);
        for dpi in scales {
            let bw = (box_w * dpi).round();
            let bh = (box_h * dpi).round();
            for glyph in ALL_GLYPHS {
                let prims = build_chrome_glyph(glyph, box_w, box_h, dpi);
                assert!(!prims.is_empty(), "{glyph:?} @ {dpi}");
                for p in prims {
                    match p {
                        GlyphPrimitive::Line { x0, y0, x1, y1, stroke_px } => {
                            assert!(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite());
                            assert!(stroke_px.is_finite() && stroke_px >= 1.0, "{glyph:?} @ {dpi}");
                            assert!((0.0..=bw).contains(&x0) && (0.0..=bw).contains(&x1), "{glyph:?} @ {dpi}");
                            assert!((0.0..=bh).contains(&y0) && (0.0..=bh).contains(&y1), "{glyph:?} @ {dpi}");
                        }
                        GlyphPrimitive::RectStroke { x, y, w, h, stroke_px } => {
                            assert!(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite());
                            assert!(stroke_px.is_finite() && stroke_px >= 1.0);
                            assert!(w >= 1.0 && h >= 1.0);
                            assert!(x >= 0.0 && y >= 0.0 && x + w <= bw + 0.01 && y + h <= bh + 0.01);
                        }
                        GlyphPrimitive::RectFill { x, y, w, h } => {
                            assert!(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite());
                            assert!(w >= 1.0 && h >= 1.0);
                            assert!(x >= 0.0 && y >= 0.0 && x + w <= bw + 0.01 && y + h <= bh + 0.01);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn align_stroke_coord_centers_odd_strokes_on_half_pixels_and_even_on_integers() {
        assert_eq!(align_stroke_coord(10.2, 1.0), 10.5);
        assert_eq!(align_stroke_coord(10.8, 3.0), 10.5);
        assert_eq!(align_stroke_coord(10.2, 2.0), 10.0);
        assert_eq!(align_stroke_coord(10.8, 4.0), 11.0);
        assert_eq!(snap_stroke_px(1.0, 1.0), 1.0);
        assert_eq!(snap_stroke_px(1.0, 1.5), 2.0);
        assert_eq!(snap_stroke_px(0.2, 1.0), 1.0);
    }
}
