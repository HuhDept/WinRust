//! Pure `Checkbox` layout, hit-testing, and visual resolution using `checkbox_dip`
//! and vector `ChromeGlyph::Check` geometry.

use super::{ControlState, ControlVisual};
use crate::{
    materials::PaintBackend,
    motion::MotionPolicy,
    style::{
        ChromeGlyph, ChromeKind, GlyphPrimitive, build_chrome_glyph,
        color::{ExtendedPalette, Rgba8},
    },
    ui_metrics::{DpiSnap, GeometrySpec, PhysPoint, PhysRect, ScaledMetrics},
};

/// Logical selection state of a checkbox.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CheckState {
    #[default]
    Unchecked,
    Checked,
    Indeterminate,
}

/// Physical-pixel geometry for a checkbox box and its accompanying label area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CheckboxLayout {
    pub bounds: PhysRect,
    pub box_rect: PhysRect,
    pub label_rect: PhysRect,
}

/// Resolved checkbox visual tokens including pixel-snapped `ChromeGlyph::Check` primitives.
#[derive(Clone, PartialEq, Debug)]
pub struct CheckboxVisual {
    pub visual: ControlVisual,
    pub box_fill: Rgba8,
    pub box_border: Rgba8,
    pub glyph: Option<ChromeGlyph>,
    pub glyph_color: Rgba8,
    pub glyph_primitives: Vec<GlyphPrimitive>,
}

/// Lays out a checkbox indicator box (`geometry.checkbox_dip`) and label inside `bounds`.
pub fn layout_checkbox(
    bounds: PhysRect,
    geometry: &GeometrySpec,
    metrics: &ScaledMetrics,
    rtl: bool,
) -> CheckboxLayout {
    let box_px = DpiSnap::dip_to_px(geometry.checkbox_dip as f32, metrics.dpi).max(8);
    let gap_px = DpiSnap::dip_to_px(8.0, metrics.dpi).max(2);
    let clamped_box = box_px.min(bounds.width().max(1)).min(bounds.height().max(1));
    let top = bounds.top + (bounds.height() - clamped_box) / 2;

    let (box_rect, label_rect) = if rtl {
        let bx = PhysRect {
            left: bounds.right - clamped_box,
            top,
            right: bounds.right,
            bottom: top + clamped_box,
        };
        let lbl = PhysRect {
            left: bounds.left,
            top: bounds.top,
            right: (bx.left - gap_px).max(bounds.left),
            bottom: bounds.bottom,
        };
        (bx, lbl)
    } else {
        let bx = PhysRect {
            left: bounds.left,
            top,
            right: bounds.left + clamped_box,
            bottom: top + clamped_box,
        };
        let lbl = PhysRect {
            left: (bx.right + gap_px).min(bounds.right),
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        };
        (bx, lbl)
    };
    CheckboxLayout { bounds, box_rect, label_rect }
}

/// Returns `true` if `pt` hits either the checkbox box or its label bounds.
pub const fn hit_test_checkbox(pt: PhysPoint, layout: &CheckboxLayout) -> bool {
    layout.bounds.contains(pt) || layout.box_rect.contains(pt)
}

/// Resolves visual tokens and pixel-snapped vector `ChromeGlyph::Check` primitives.
#[allow(clippy::too_many_arguments)]
pub fn resolve_checkbox(
    state: ControlState,
    checked: CheckState,
    palette: &ExtendedPalette,
    geometry: &GeometrySpec,
    metrics: &ScaledMetrics,
    motion: &MotionPolicy,
    chrome: ChromeKind,
    backend: PaintBackend,
    reduced_motion: bool,
) -> CheckboxVisual {
    let active = checked != CheckState::Unchecked;
    let visual = ControlVisual::resolve(
        state, palette, metrics, motion, chrome, backend, reduced_motion, active,
    );
    let (box_fill, box_border, glyph_color) = match (checked, state) {
        (CheckState::Unchecked, ControlState::Disabled) => {
            (palette.control_disabled, palette.stroke_secondary, palette.text_disabled)
        }
        (CheckState::Unchecked, _) => (visual.bg, visual.border, palette.text_primary),
        (_, ControlState::Disabled) => {
            (palette.control_disabled, palette.stroke_secondary, palette.text_disabled)
        }
        _ => (visual.bg, visual.border, palette.on_accent),
    };

    let glyph = match checked {
        CheckState::Checked => Some(ChromeGlyph::Check),
        CheckState::Indeterminate => Some(ChromeGlyph::Minimize),
        CheckState::Unchecked => None,
    };
    let box_dip = geometry.checkbox_dip.max(8) as f32;
    let glyph_primitives = glyph
        .map(|g| build_chrome_glyph(g, box_dip, box_dip, metrics.scale))
        .unwrap_or_default();

    CheckboxVisual { visual, box_fill, box_border, glyph, glyph_color, glyph_primitives }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{BarSurfaceKind, CardAnchor, CornerMode, OnAccentMode, PALS},
        ui_metrics::WindowThemeState,
    };

    #[test]
    fn checkbox_layout_ltr_rtl_and_vector_check_glyph() {
        let geom = GeometrySpec::derive_from(CornerMode::Round, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let metrics = ScaledMetrics::compute(&geom, WindowThemeState::new(true, false, 120));
        let pal = ExtendedPalette::derive_from(
            PALS[0], false, OnAccentMode::Auto, CardAnchor::MixBgText, BarSurfaceKind::Frosted, ChromeKind::Modern,
        );
        let motion = MotionPolicy::derive_from(ChromeKind::Modern, BarSurfaceKind::Frosted);
        let bounds = PhysRect { left: 0, top: 0, right: 200, bottom: 32 };

        let ltr = layout_checkbox(bounds, &geom, &metrics, false);
        assert_eq!(ltr.box_rect.left, 0);
        assert_eq!(ltr.box_rect.width(), DpiSnap::dip_to_px(geom.checkbox_dip as f32, 120));
        assert!(ltr.label_rect.left > ltr.box_rect.right);
        assert!(hit_test_checkbox(PhysPoint { x: 10, y: 16 }, &ltr));
        assert!(!hit_test_checkbox(PhysPoint { x: 205, y: 16 }, &ltr));

        let rtl = layout_checkbox(bounds, &geom, &metrics, true);
        assert_eq!(rtl.box_rect.right, 200);
        assert!(rtl.label_rect.right < rtl.box_rect.left);

        let checked = resolve_checkbox(
            ControlState::Rest, CheckState::Checked, &pal, &geom, &metrics, &motion,
            ChromeKind::Modern, PaintBackend::Tier1GdiOpaque, false,
        );
        assert_eq!(checked.glyph, Some(ChromeGlyph::Check));
        assert!(!checked.glyph_primitives.is_empty());

        let unchecked = resolve_checkbox(
            ControlState::Rest, CheckState::Unchecked, &pal, &geom, &metrics, &motion,
            ChromeKind::Modern, PaintBackend::Tier1GdiOpaque, false,
        );
        assert_eq!(unchecked.glyph, None);
        assert!(unchecked.glyph_primitives.is_empty());
    }
}
