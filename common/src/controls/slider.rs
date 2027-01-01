//! Pure horizontal `Slider` layout, hit-testing, and drag math in physical pixels
//! with clamping and RTL support.

use super::{ControlState, ControlVisual};
use crate::{
    materials::PaintBackend,
    motion::MotionPolicy,
    style::{
        ChromeKind,
        color::{ExtendedPalette, Rgba8},
    },
    ui_metrics::{DpiSnap, GeometrySpec, PhysPoint, PhysRect, ScaledMetrics},
};

/// Result of hit-testing a point against a slider.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SliderHit {
    None,
    Track,
    Thumb,
}

/// Physical-pixel geometry for a slider track, active fill segment, and thumb.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SliderLayout {
    pub bounds: PhysRect,
    pub track_rect: PhysRect,
    pub active_track_rect: PhysRect,
    pub thumb_rect: PhysRect,
    pub thumb_center_x: i32,
}

/// Resolved visual tokens for a slider.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SliderVisual {
    pub visual: ControlVisual,
    pub track_bg: Rgba8,
    pub active_fill: Rgba8,
    pub thumb_fill: Rgba8,
    pub thumb_border: Rgba8,
}

/// Computes slider track and thumb rectangles in physical `i32` pixels for `value` clamped to `[0.0, 1.0]`.
pub fn layout_slider(
    bounds: PhysRect,
    value: f32,
    geometry: &GeometrySpec,
    metrics: &ScaledMetrics,
    rtl: bool,
) -> SliderLayout {
    let t = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
    let track_h = DpiSnap::dip_to_px(geometry.slider_track_dip as f32, metrics.dpi).max(2);
    let thumb_d = DpiSnap::dip_to_px((geometry.slider_track_dip * 4).max(16) as f32, metrics.dpi)
        .max(8)
        .min(bounds.height().max(8));
    let half_thumb = thumb_d / 2;

    let min_x = bounds.left.saturating_add(half_thumb);
    let max_x = bounds.right.saturating_sub(half_thumb).max(min_x);
    let span = (max_x - min_x) as f32;
    let frac = if rtl { 1.0 - t } else { t };
    let thumb_center_x = min_x + (span * frac).round() as i32;

    let cy = bounds.top + bounds.height() / 2;
    let track_top = cy - track_h / 2;
    let track_rect = PhysRect {
        left: min_x,
        top: track_top,
        right: max_x,
        bottom: track_top + track_h,
    };
    let active_track_rect = if rtl {
        PhysRect { left: thumb_center_x, top: track_top, right: max_x, bottom: track_top + track_h }
    } else {
        PhysRect { left: min_x, top: track_top, right: thumb_center_x, bottom: track_top + track_h }
    };
    let thumb_top = cy - half_thumb;
    let thumb_rect = PhysRect {
        left: thumb_center_x - half_thumb,
        top: thumb_top,
        right: thumb_center_x - half_thumb + thumb_d,
        bottom: thumb_top + thumb_d,
    };

    SliderLayout { bounds, track_rect, active_track_rect, thumb_rect, thumb_center_x }
}

/// Hit-tests `pt` against the slider thumb and bounds.
pub const fn hit_test_slider(pt: PhysPoint, layout: &SliderLayout) -> SliderHit {
    if layout.thumb_rect.contains(pt) {
        SliderHit::Thumb
    } else if layout.bounds.contains(pt) {
        SliderHit::Track
    } else {
        SliderHit::None
    }
}

/// Converts a physical drag coordinate `x_px` into a normalized slider value in `[0.0, 1.0]`.
pub fn value_from_drag_x(x_px: i32, layout: &SliderLayout, rtl: bool) -> f32 {
    let min_x = layout.track_rect.left;
    let max_x = layout.track_rect.right;
    let span = max_x - min_x;
    if span <= 0 {
        return 0.0;
    }
    let raw = ((x_px - min_x) as f32 / span as f32).clamp(0.0, 1.0);
    if rtl { 1.0 - raw } else { raw }
}

/// Resolves visual tokens for slider track, active fill, and thumb.
#[allow(clippy::too_many_arguments)]
pub fn resolve_slider_visual(
    state: ControlState,
    palette: &ExtendedPalette,
    metrics: &ScaledMetrics,
    motion: &MotionPolicy,
    chrome: ChromeKind,
    backend: PaintBackend,
    reduced_motion: bool,
) -> SliderVisual {
    let visual = ControlVisual::resolve(
        state, palette, metrics, motion, chrome, backend, reduced_motion, false,
    );
    let active_fill = match state {
        ControlState::Disabled => palette.stroke_secondary,
        ControlState::Hover => palette.accent_ramp.light1,
        ControlState::Pressed => palette.accent_ramp.dark1,
        _ => palette.accent_ramp.base,
    };
    let thumb_fill = match state {
        ControlState::Disabled => palette.control_disabled,
        ControlState::Pressed => palette.accent_ramp.dark1,
        ControlState::Hover => palette.accent_ramp.light1,
        _ => palette.accent_ramp.base,
    };
    SliderVisual {
        visual,
        track_bg: palette.stroke_default,
        active_fill,
        thumb_fill,
        thumb_border: visual.border,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{BarSurfaceKind, CornerMode},
        ui_metrics::WindowThemeState,
    };

    #[test]
    fn slider_clamping_drag_math_and_rtl_support() {
        let geom = GeometrySpec::derive_from(CornerMode::Round, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let metrics = ScaledMetrics::compute(&geom, WindowThemeState::new(true, false, 96));
        let bounds = PhysRect { left: -200, top: 10, right: 0, bottom: 34 };

        // Out-of-range and NaN values clamp cleanly into [0.0, 1.0].
        let lo = layout_slider(bounds, -5.0, &geom, &metrics, false);
        let hi = layout_slider(bounds, 5.0, &geom, &metrics, false);
        let nan = layout_slider(bounds, f32::NAN, &geom, &metrics, false);
        assert_eq!(lo.thumb_center_x, lo.track_rect.left);
        assert_eq!(hi.thumb_center_x, hi.track_rect.right);
        assert_eq!(nan.thumb_center_x, lo.thumb_center_x);

        // Midpoint hit-test & drag round-trip in LTR.
        let mid = layout_slider(bounds, 0.5, &geom, &metrics, false);
        assert_eq!(hit_test_slider(PhysPoint { x: mid.thumb_center_x, y: 22 }, &mid), SliderHit::Thumb);
        assert_eq!(hit_test_slider(PhysPoint { x: mid.track_rect.left, y: 22 }, &mid), SliderHit::Track);
        assert_eq!(hit_test_slider(PhysPoint { x: 50, y: 22 }, &mid), SliderHit::None);
        assert!((value_from_drag_x(mid.thumb_center_x, &mid, false) - 0.5).abs() < 0.02);
        assert_eq!(value_from_drag_x(-1000, &mid, false), 0.0);
        assert_eq!(value_from_drag_x(1000, &mid, false), 1.0);

        // RTL mirrors thumb position and drag direction.
        let rtl_quarter = layout_slider(bounds, 0.25, &geom, &metrics, true);
        assert!(rtl_quarter.thumb_center_x > mid.thumb_center_x);
        assert!((value_from_drag_x(rtl_quarter.thumb_center_x, &rtl_quarter, true) - 0.25).abs() < 0.02);
    }
}
