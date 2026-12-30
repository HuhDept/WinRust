//! Declarative material render pass parameters and unified `PaintBackend` selection.
//!
//! Pure definitions shared by Tier 2 GPU pipelines and Tier 1 GDI fallback painters.

use super::device::SurfaceComposition;
use crate::style::color::{InterpolationSpace, Rgba8, mix_rgba};
use crate::style::sys_ctx::{MaterialTier, SystemThemeContext, effective_tier};

/// Static diagonal reflection angle in degrees (no parallax on `WM_MOVE` in v1).
pub const AERO_STATIC_REFLECTION_ANGLE_DEG: f32 = 54.0;
/// Standard Aero caption text glow radius in DIPs.
pub const AERO_TEXT_GLOW_RADIUS_DIP: f32 = 15.0;

/// Declarative parameters for Windows 7 Aero Glass frame and surface overlays.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AeroPassParams {
    pub static_reflection_angle_deg: f32,
    pub bevel_outer: Rgba8,
    pub bevel_inner: Rgba8,
    pub text_glow_radius_dip: f32,
    /// Habilita el desplazamiento de la reflexión en diagonal 54° por paralaje en `WM_MOVE`.
    pub reflection_parallax: bool,
    /// Fase de desplazamiento en píxeles aplicada a la reflexión diagonal cuando
    /// `reflection_parallax` es `true`.
    pub reflection_phase_px: f32,
}

impl Default for AeroPassParams {
    fn default() -> Self {
        Self {
            static_reflection_angle_deg: AERO_STATIC_REFLECTION_ANGLE_DEG,
            bevel_outer: Rgba8::new(0, 0, 0, 179),
            bevel_inner: Rgba8::new(255, 255, 255, 191),
            text_glow_radius_dip: AERO_TEXT_GLOW_RADIUS_DIP,
            reflection_parallax: false,
            reflection_phase_px: 0.0,
        }
    }
}

impl AeroPassParams {
    /// Builds `AeroPassParams` from live or parsed `AeroColorizationParams`.
    pub fn from_colorization(params: super::aero_colorization::AeroColorizationParams) -> Self {
        params.to_pass_params()
    }
}

/// Declarative parameters for Fluent Acrylic overlay composition.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AcrylicOverlayParams {
    pub exclusion_alpha: f32,
    pub tint: Rgba8,
    pub tint_luminosity_opacity: f32,
    pub noise_opacity: f32,
}

impl AcrylicOverlayParams {
    pub const fn new(tint: Rgba8) -> Self {
        Self {
            exclusion_alpha: 0.10,
            tint,
            tint_luminosity_opacity: 0.50,
            noise_opacity: 0.04,
        }
    }
}

/// Generates a deterministic 64×64 monochrome acrylic noise tile without external RNG crates.
pub fn generate_noise_tile_64() -> [u8; 64 * 64] {
    let mut tile = [0u8; 64 * 64];
    let mut state: u32 = 0x5752_4143; // "WRAC"
    for byte in &mut tile {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        *byte = (state >> 24) as u8;
    }
    tile
}

/// Windows XP Luna / Royale / Zune gradient presets.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LunaVariant {
    Blue,
    Olive,
    Silver,
    Royale,
    Zune,
}

/// Single vertical gradient stop at normalized position `pos` in `[0.0, 1.0]`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GradientStop {
    pub pos: f32,
    pub color: Rgba8,
}

/// Multi-stop sRGB vertical gradient parameters for Luna-family titlebars and chrome.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LunaGradientParams {
    pub variant: LunaVariant,
    pub stops: &'static [GradientStop],
}

const LUNA_BLUE_STOPS: &[GradientStop] = &[
    GradientStop { pos: 0.00, color: Rgba8::opaque(0x3D, 0x95, 0xFF) },
    GradientStop { pos: 0.12, color: Rgba8::opaque(0x00, 0x58, 0xEE) },
    GradientStop { pos: 0.85, color: Rgba8::opaque(0x00, 0x4E, 0xDD) },
    GradientStop { pos: 1.00, color: Rgba8::opaque(0x00, 0x3D, 0xB3) },
];

const LUNA_OLIVE_STOPS: &[GradientStop] = &[
    GradientStop { pos: 0.00, color: Rgba8::opaque(0xC7, 0xD2, 0x9E) },
    GradientStop { pos: 0.14, color: Rgba8::opaque(0x9C, 0xAE, 0x6E) },
    GradientStop { pos: 0.86, color: Rgba8::opaque(0x88, 0x9B, 0x58) },
    GradientStop { pos: 1.00, color: Rgba8::opaque(0x6E, 0x80, 0x42) },
];

const LUNA_SILVER_STOPS: &[GradientStop] = &[
    GradientStop { pos: 0.00, color: Rgba8::opaque(0xE8, 0xE9, 0xF0) },
    GradientStop { pos: 0.15, color: Rgba8::opaque(0xC3, 0xC6, 0xD6) },
    GradientStop { pos: 0.85, color: Rgba8::opaque(0xA7, 0xAB, 0xBD) },
    GradientStop { pos: 1.00, color: Rgba8::opaque(0x8B, 0x8F, 0xA3) },
];

const LUNA_ROYALE_STOPS: &[GradientStop] = &[
    GradientStop { pos: 0.00, color: Rgba8::opaque(0x52, 0x8E, 0xD9) },
    GradientStop { pos: 0.45, color: Rgba8::opaque(0x2B, 0x63, 0xB8) },
    GradientStop { pos: 0.50, color: Rgba8::opaque(0x1B, 0x4E, 0x9C) },
    GradientStop { pos: 1.00, color: Rgba8::opaque(0x26, 0x61, 0xB5) },
];

const LUNA_ZUNE_STOPS: &[GradientStop] = &[
    GradientStop { pos: 0.00, color: Rgba8::opaque(0x4E, 0x4E, 0x52) },
    GradientStop { pos: 0.45, color: Rgba8::opaque(0x2E, 0x2E, 0x31) },
    GradientStop { pos: 0.52, color: Rgba8::opaque(0x1F, 0x1F, 0x22) },
    GradientStop { pos: 1.00, color: Rgba8::opaque(0x2C, 0x2C, 0x30) },
];

impl LunaGradientParams {
    pub const fn for_variant(variant: LunaVariant) -> Self {
        let stops = match variant {
            LunaVariant::Blue => LUNA_BLUE_STOPS,
            LunaVariant::Olive => LUNA_OLIVE_STOPS,
            LunaVariant::Silver => LUNA_SILVER_STOPS,
            LunaVariant::Royale => LUNA_ROYALE_STOPS,
            LunaVariant::Zune => LUNA_ZUNE_STOPS,
        };
        Self { variant, stops }
    }
}

/// Samples a multi-stop vertical gradient at `t` in `[0.0, 1.0]` using `InterpolationSpace::Srgb`.
pub fn sample_vertical_srgb(stops: &[GradientStop], t: f32) -> Rgba8 {
    if stops.is_empty() {
        return Rgba8::opaque(0, 0, 0);
    }
    let t = t.clamp(0.0, 1.0);
    if t <= stops[0].pos {
        return stops[0].color;
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t <= b.pos {
            let span = (b.pos - a.pos).max(1e-6);
            let local = ((t - a.pos) / span).clamp(0.0, 1.0);
            return mix_rgba(a.color, b.color, local, InterpolationSpace::Srgb);
        }
    }
    stops[stops.len() - 1].color
}

/// WinUI 3 / Fluent 3 px vertical elevation control border (`top_stroke` -> `bottom_stroke`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ElevationBorderParams {
    pub top_stroke: Rgba8,
    pub bottom_stroke: Rgba8,
    pub transition_px: u32,
}

impl ElevationBorderParams {
    pub const fn new(top_stroke: Rgba8, bottom_stroke: Rgba8) -> Self {
        Self {
            top_stroke,
            bottom_stroke,
            transition_px: 3,
        }
    }
}

/// Unified rendering backend chosen from `effective_tier(...)` and window `SurfaceComposition`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PaintBackend {
    Tier2Gpu { composition: SurfaceComposition },
    Tier1GdiOpaque,
    Tier0HighContrast,
}

impl PaintBackend {
    /// Selects the concrete paint backend for a window given system context, faults, and composition mode.
    pub fn select(
        ctx: &SystemThemeContext,
        requested: Option<MaterialTier>,
        gpu_faulted: bool,
        allow_hc_override: bool,
        composition: SurfaceComposition,
    ) -> Self {
        match effective_tier(ctx, requested, gpu_faulted, allow_hc_override) {
            MaterialTier::Tier0HighContrast => Self::Tier0HighContrast,
            MaterialTier::Tier1OpaqueGdi => Self::Tier1GdiOpaque,
            MaterialTier::Tier2GpuHw => match composition {
                SurfaceComposition::DCompLayered => Self::Tier2Gpu { composition },
                SurfaceComposition::HybridGdiClient => Self::Tier1GdiOpaque,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aero_pass_defaults_reflect_at_54_degrees_without_parallax() {
        assert!((AeroPassParams::default().static_reflection_angle_deg - 54.0).abs() < 1e-5);
        assert!(!AeroPassParams::default().reflection_parallax);
        assert!((AeroPassParams::default().reflection_phase_px - 0.0).abs() < 1e-5);
    }

    #[test]
    fn luna_gradient_samples_in_srgb_space() {
        let stops = [
            GradientStop { pos: 0.0, color: Rgba8::opaque(0, 100, 200) },
            GradientStop { pos: 1.0, color: Rgba8::opaque(100, 200, 100) },
        ];
        assert_eq!(sample_vertical_srgb(&stops, 0.5), Rgba8::opaque(50, 150, 150));
        let blue = LunaGradientParams::for_variant(LunaVariant::Blue);
        assert_eq!(sample_vertical_srgb(blue.stops, 0.0), blue.stops[0].color);
        assert_eq!(sample_vertical_srgb(blue.stops, 1.0), blue.stops[blue.stops.len() - 1].color);
    }

    #[test]
    fn acrylic_noise_tile_is_deterministic_and_non_uniform() {
        let a = generate_noise_tile_64();
        let b = generate_noise_tile_64();
        assert_eq!(a, b);
        assert!(a.iter().any(|&v| v != a[0]));
    }

    #[test]
    fn paint_backend_selects_tier2_only_for_dcomp_without_faults() {
        let ctx = SystemThemeContext {
            high_contrast: false,
            sys_hc_colors: None,
            enable_transparency: true,
            battery_saver: false,
            remote_session: false,
            reduced_motion: false,
            dwm_colorization: None,
            apps_use_light_theme: false,
        };
        assert_eq!(
            PaintBackend::select(&ctx, None, false, false, SurfaceComposition::DCompLayered),
            PaintBackend::Tier2Gpu { composition: SurfaceComposition::DCompLayered }
        );
        assert_eq!(
            PaintBackend::select(&ctx, None, false, false, SurfaceComposition::HybridGdiClient),
            PaintBackend::Tier1GdiOpaque
        );
        assert_eq!(
            PaintBackend::select(&ctx, None, true, false, SurfaceComposition::DCompLayered),
            PaintBackend::Tier1GdiOpaque
        );
    }
}
