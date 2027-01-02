//! Pure `PushButton` layout, hit-testing, and visual resolution across classic bevel,
//! Win7 gloss, and Fluent elevation styles.

use super::{ControlState, ControlVisual};
use crate::{
    materials::PaintBackend,
    motion::MotionPolicy,
    style::{
        ChromeKind,
        color::{ExtendedPalette, InterpolationSpace, Rgba8, mix_rgba},
    },
    ui_metrics::{DpiSnap, GeometrySpec, PhysPoint, PhysRect, ScaledMetrics},
};

/// Visual rendering family for push buttons derived from `ChromeKind`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ButtonStyle {
    Bevel98,
    Gloss7,
    FlatFluent,
    Glass,
}

impl ButtonStyle {
    pub const fn from_chrome(chrome: ChromeKind) -> Self {
        match chrome {
            ChromeKind::Win98Bevel => Self::Bevel98,
            ChromeKind::WinXpLuna | ChromeKind::Win7Gloss => Self::Gloss7,
            ChromeKind::Glass => Self::Glass,
            ChromeKind::Modern => Self::FlatFluent,
        }
    }
}

/// Physical-pixel layout of a push button enforcing `GeometrySpec::push_btn_min_dip`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PushButtonLayout {
    pub rect: PhysRect,
    pub content_rect: PhysRect,
    pub min_size_px: (i32, i32),
}

/// Resolved visual tokens for a push button (bevel, gloss band, or Fluent elevation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PushButtonVisual {
    pub visual: ControlVisual,
    pub style: ButtonStyle,
    pub gloss_top_band: Option<PhysRect>,
    pub bevel_light: Option<Rgba8>,
    pub bevel_dark: Option<Rgba8>,
    pub accent_fill: bool,
}

/// Computes the minimum physical `(width, height)` for a push button at `dpi`.
pub fn min_button_size_px(geometry: &GeometrySpec, dpi: u32) -> (i32, i32) {
    let min_w = DpiSnap::dip_to_px(geometry.push_btn_min_dip.0 as f32, dpi).max(1);
    let min_h = DpiSnap::dip_to_px(geometry.push_btn_min_dip.1 as f32, dpi).max(1);
    (min_w, min_h)
}

/// Computes button bounds at `origin`, clamping size up to `geometry.push_btn_min_dip`.
pub fn layout_push_button(
    origin: PhysPoint,
    desired_size: (i32, i32),
    geometry: &GeometrySpec,
    metrics: &ScaledMetrics,
) -> PushButtonLayout {
    let min_size_px = min_button_size_px(geometry, metrics.dpi);
    let w = desired_size.0.max(min_size_px.0);
    let h = desired_size.1.max(min_size_px.1);
    let rect = PhysRect {
        left: origin.x,
        top: origin.y,
        right: origin.x.saturating_add(w),
        bottom: origin.y.saturating_add(h),
    };
    let pad_x = DpiSnap::dip_to_px(8.0, metrics.dpi).max(2);
    let pad_y = DpiSnap::dip_to_px(4.0, metrics.dpi).max(1);
    let content_rect = PhysRect {
        left: (rect.left + pad_x).min(rect.right),
        top: (rect.top + pad_y).min(rect.bottom),
        right: (rect.right - pad_x).max(rect.left),
        bottom: (rect.bottom - pad_y).max(rect.top),
    };
    PushButtonLayout { rect, content_rect, min_size_px }
}

/// Pure hit-test against a `PushButtonLayout`.
pub const fn hit_test_button(pt: PhysPoint, layout: &PushButtonLayout) -> bool {
    layout.rect.contains(pt)
}

/// Resolves complete visual tokens for a push button.
#[allow(clippy::too_many_arguments)]
pub fn resolve_push_button(
    layout: &PushButtonLayout,
    state: ControlState,
    palette: &ExtendedPalette,
    metrics: &ScaledMetrics,
    motion: &MotionPolicy,
    chrome: ChromeKind,
    backend: PaintBackend,
    reduced_motion: bool,
    accent: bool,
) -> PushButtonVisual {
    let style = ButtonStyle::from_chrome(chrome);
    let visual = ControlVisual::resolve(
        state, palette, metrics, motion, chrome, backend, reduced_motion, accent,
    );
    let gloss_top_band = if style == ButtonStyle::Gloss7 && !layout.rect.is_empty() {
        let mid_y = layout.rect.top + layout.rect.height() / 2;
        Some(PhysRect {
            left: layout.rect.left + 1,
            top: layout.rect.top + 1,
            right: (layout.rect.right - 1).max(layout.rect.left + 1),
            bottom: mid_y.max(layout.rect.top + 1),
        })
    } else {
        None
    };

    let (bevel_light, bevel_dark) = if style == ButtonStyle::Bevel98 {
        let light = Rgba8::opaque(255, 255, 255);
        let dark = mix_rgba(palette.stroke_default, Rgba8::opaque(0, 0, 0), 0.45, InterpolationSpace::Srgb);
        if state == ControlState::Pressed { (Some(dark), Some(light)) } else { (Some(light), Some(dark)) }
    } else {
        (None, None)
    };

    PushButtonVisual {
        visual,
        style,
        gloss_top_band,
        bevel_light,
        bevel_dark,
        accent_fill: accent && state != ControlState::Disabled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{BarSurfaceKind, CardAnchor, CornerMode, OnAccentMode, PALS},
        ui_metrics::WindowThemeState,
    };

    #[test]
    fn push_button_enforces_min_dip_and_resolves_era_styles() {
        for (chrome, surface, expected_style) in [
            (ChromeKind::Win98Bevel, BarSurfaceKind::Win98Bevel, ButtonStyle::Bevel98),
            (ChromeKind::Win7Gloss, BarSurfaceKind::Win7Aero, ButtonStyle::Gloss7),
            (ChromeKind::Modern, BarSurfaceKind::Frosted, ButtonStyle::FlatFluent),
        ] {
            let geom = GeometrySpec::derive_from(CornerMode::Round, chrome, surface);
            let metrics = ScaledMetrics::compute(&geom, WindowThemeState::new(true, false, 144));
            let pal = ExtendedPalette::derive_from(PALS[0], false, OnAccentMode::Auto, CardAnchor::MixBgText, surface, chrome);
            let motion = MotionPolicy::derive_from(chrome, surface);

            // Smaller requested size is clamped up to push_btn_min_dip * 1.5
            let layout = layout_push_button(PhysPoint { x: 10, y: 20 }, (10, 10), &geom, &metrics);
            assert_eq!(layout.rect.width(), layout.min_size_px.0);
            assert_eq!(layout.rect.height(), layout.min_size_px.1);
            assert!(hit_test_button(PhysPoint { x: 10, y: 20 }, &layout));
            assert!(!hit_test_button(PhysPoint { x: 9, y: 20 }, &layout));

            let vis = resolve_push_button(
                &layout, ControlState::Rest, &pal, &metrics, &motion, chrome, PaintBackend::Tier1GdiOpaque, false, false,
            );
            assert_eq!(vis.style, expected_style);
            assert_eq!(vis.gloss_top_band.is_some(), expected_style == ButtonStyle::Gloss7);
            assert_eq!(vis.bevel_light.is_some(), expected_style == ButtonStyle::Bevel98);
            assert_eq!(vis.visual.elevation_border.is_some(), expected_style == ButtonStyle::FlatFluent);
        }
    }
}
