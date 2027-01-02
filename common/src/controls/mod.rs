//! Shared backend-independent UI control primitives built on `ExtendedPalette`,
//! `ScaledMetrics`, `MotionPolicy`, `ChromeGlyph`, and `PaintBackend`.
//!
//! Pure layout, hit-testing, and visual token resolution with zero GDI/D2D coupling
//! and zero `Style::*` branching.

pub mod button;
pub mod checkbox;
pub mod scrollbar;
pub mod slider;
pub mod tabs;

pub use button::{
    ButtonStyle, PushButtonLayout, PushButtonVisual, hit_test_button, layout_push_button,
    min_button_size_px, resolve_push_button,
};
pub use checkbox::{
    CheckState, CheckboxLayout, CheckboxVisual, hit_test_checkbox, layout_checkbox,
    resolve_checkbox,
};
pub use scrollbar::ConsciousScrollbar;
pub use slider::{
    SliderHit, SliderLayout, SliderVisual, hit_test_slider, layout_slider, resolve_slider_visual,
    value_from_drag_x,
};
pub use tabs::{
    TabBarLayout, TabItemLayout, TabItemVisual, TabStyle, hit_test_tab_bar, layout_tab_bar,
    resolve_tab_item,
};

use crate::{
    materials::{ElevationBorderParams, PaintBackend},
    motion::{MotionPolicy, MotionRole},
    style::{
        ChromeKind,
        color::{ExtendedPalette, InterpolationSpace, Rgba8, mix_rgba},
    },
    ui_metrics::ScaledMetrics,
};

/// Interactive state shared by all controls.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ControlState {
    #[default]
    Rest,
    Hover,
    Pressed,
    Focused,
    Disabled,
}

/// Resolved visual tokens for a control surface independent of the paint backend.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ControlVisual {
    pub bg: Rgba8,
    pub border: Rgba8,
    pub fg: Rgba8,
    pub radius_px: i32,
    pub elevation_border: Option<ElevationBorderParams>,
    pub transition_ms: u32,
    pub backend: PaintBackend,
}

impl ControlVisual {
    /// Resolves background, border, foreground, radius, elevation border, and transition timing
    /// from declarative theme capabilities.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve(
        state: ControlState,
        palette: &ExtendedPalette,
        metrics: &ScaledMetrics,
        motion: &MotionPolicy,
        chrome: ChromeKind,
        backend: PaintBackend,
        reduced_motion: bool,
        accent: bool,
    ) -> Self {
        let (bg, fg, border) = if accent {
            match state {
                ControlState::Disabled => (palette.control_disabled, palette.text_disabled, palette.stroke_secondary),
                ControlState::Pressed => (palette.accent_ramp.dark1, palette.on_accent, palette.accent_ramp.dark1),
                ControlState::Hover => (palette.accent_ramp.light1, palette.on_accent, palette.accent_ramp.light1),
                ControlState::Focused => (palette.accent_ramp.base, palette.on_accent, palette.text_primary),
                ControlState::Rest => (palette.accent_ramp.base, palette.on_accent, palette.accent_ramp.base),
            }
        } else {
            match state {
                ControlState::Disabled => (palette.control_disabled, palette.text_disabled, palette.stroke_secondary),
                ControlState::Pressed => (palette.control_pressed, palette.text_primary, palette.stroke_secondary),
                ControlState::Hover => (palette.control_hover, palette.text_primary, palette.stroke_default),
                ControlState::Focused => (palette.control_rest, palette.text_primary, palette.accent_ramp.base),
                ControlState::Rest => (palette.control_rest, palette.text_primary, palette.stroke_default),
            }
        };

        let elevation_border = match chrome {
            ChromeKind::Modern | ChromeKind::Glass
                if !matches!(state, ControlState::Pressed | ControlState::Disabled) =>
            {
                let top = mix_rgba(border, Rgba8::opaque(255, 255, 255), 0.18, InterpolationSpace::Srgb);
                let bottom = mix_rgba(border, Rgba8::opaque(0, 0, 0), 0.20, InterpolationSpace::Srgb);
                Some(ElevationBorderParams::new(top, bottom))
            }
            _ => None,
        };

        let radius_px = if chrome == ChromeKind::Win98Bevel { 0 } else { metrics.control_radius_px };
        let transition_ms = motion.effective_duration_ms(MotionRole::ControlState, reduced_motion);

        Self { bg, border, fg, radius_px, elevation_border, transition_ms, backend }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{BarSurfaceKind, CardAnchor, CornerMode, OnAccentMode, PALS},
        ui_metrics::{GeometrySpec, WindowThemeState},
    };

    #[test]
    fn control_visual_resolves_elevation_and_reduced_motion() {
        let pal = ExtendedPalette::derive_from(
            PALS[0],
            false,
            OnAccentMode::Auto,
            CardAnchor::MixBgText,
            BarSurfaceKind::Frosted,
            ChromeKind::Modern,
        );
        let geom = GeometrySpec::derive_from(CornerMode::Round, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let metrics = ScaledMetrics::compute(&geom, WindowThemeState::new(true, false, 96));
        let motion = MotionPolicy::derive_from(ChromeKind::Modern, BarSurfaceKind::Frosted);

        let rest = ControlVisual::resolve(
            ControlState::Rest, &pal, &metrics, &motion, ChromeKind::Modern, PaintBackend::Tier1GdiOpaque, false, false,
        );
        assert_eq!(rest.radius_px, 4);
        assert!(rest.elevation_border.is_some());
        assert_eq!(rest.elevation_border.unwrap().transition_px, 3);
        assert!(rest.transition_ms > 0);

        let reduced = ControlVisual::resolve(
            ControlState::Hover, &pal, &metrics, &motion, ChromeKind::Modern, PaintBackend::Tier1GdiOpaque, true, true,
        );
        assert_eq!(reduced.transition_ms, 0);
        assert_eq!(reduced.bg, pal.accent_ramp.light1);
        assert_eq!(reduced.fg, pal.on_accent);

        let pressed = ControlVisual::resolve(
            ControlState::Pressed, &pal, &metrics, &motion, ChromeKind::Modern, PaintBackend::Tier1GdiOpaque, false, false,
        );
        assert!(pressed.elevation_border.is_none());
    }
}
