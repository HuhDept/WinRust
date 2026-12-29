//! Colour mixing, accent ramp derivation, Aero glass balances, and two-level palette overrides.

use super::{
    ExtendedPalette, InterpolationSpace, Rgba8, linear_to_srgb_u8, srgb_u8_to_linear,
};
use crate::style::Pal;

const WHITE: Rgba8 = Rgba8::opaque(255, 255, 255);
const BLACK: Rgba8 = Rgba8::opaque(0, 0, 0);

/// Interpolates `a` toward `b` by `t` in `[0.0, 1.0]` using either encoded sRGB or linear light.
pub fn mix_rgba(a: Rgba8, b: Rgba8, t: f32, space: InterpolationSpace) -> Rgba8 {
    let t = t.clamp(0.0, 1.0);
    let lerp_u8 = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    let alpha = lerp_u8(a.a, b.a);
    match space {
        InterpolationSpace::Srgb => {
            Rgba8::new(lerp_u8(a.r, b.r), lerp_u8(a.g, b.g), lerp_u8(a.b, b.b), alpha)
        }
        InterpolationSpace::Linear => {
            let lerp_lin = |x: u8, y: u8| {
                let lx = srgb_u8_to_linear(x);
                let ly = srgb_u8_to_linear(y);
                linear_to_srgb_u8(lx + (ly - lx) * t)
            };
            Rgba8::new(lerp_lin(a.r, b.r), lerp_lin(a.g, b.g), lerp_lin(a.b, b.b), alpha)
        }
    }
}

/// Seven-step accent ramp derived from a single seed accent colour.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AccentRamp {
    pub light3: Rgba8,
    pub light2: Rgba8,
    pub light1: Rgba8,
    pub base: Rgba8,
    pub dark1: Rgba8,
    pub dark2: Rgba8,
    pub dark3: Rgba8,
}

impl AccentRamp {
    /// Derives three lighter tints and three darker shades from `base` in `space`.
    pub fn derive(base: Rgba8, space: InterpolationSpace) -> Self {
        let base = base.with_alpha(255);
        Self {
            light3: mix_rgba(base, WHITE, 0.68, space),
            light2: mix_rgba(base, WHITE, 0.44, space),
            light1: mix_rgba(base, WHITE, 0.22, space),
            base,
            dark1: mix_rgba(base, BLACK, 0.18, space),
            dark2: mix_rgba(base, BLACK, 0.36, space),
            dark3: mix_rgba(base, BLACK, 0.56, space),
        }
    }
}

/// Windows 7 Aero Glass colour / afterglow / blur balance parameters for active and inactive frames.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct AeroBalances {
    pub color: f32,
    pub afterglow: f32,
    pub blur: f32,
    pub inactive_color_factor: f32,
    pub inactive_afterglow: f32,
    pub inactive_blur: f32,
}

impl Default for AeroBalances {
    fn default() -> Self {
        Self {
            color: 0.45,
            afterglow: 0.35,
            blur: 0.20,
            inactive_color_factor: 0.40,
            inactive_afterglow: 0.30,
            inactive_blur: 0.55,
        }
    }
}

impl AeroBalances {
    /// Computes the active glass tint with encoded opacity from base colourisation and afterglow.
    pub fn active_tint(self, base: Rgba8, afterglow: Rgba8) -> Rgba8 {
        let color_w = self.color.clamp(0.0, 1.0);
        let glow_w = self.afterglow.clamp(0.0, 1.0);
        let total = (color_w + glow_w).max(1e-4);
        let blended = mix_rgba(base, afterglow, glow_w / total, InterpolationSpace::Srgb);
        let alpha = ((1.0 - self.blur.clamp(0.0, 1.0)) * 255.0).round().clamp(0.0, 255.0) as u8;
        blended.with_alpha(alpha)
    }

    /// Computes the attenuated inactive glass tint for unfocused Aero windows.
    pub fn inactive_tint(self, base: Rgba8, afterglow: Rgba8) -> Rgba8 {
        let color_w = (self.color * self.inactive_color_factor).clamp(0.0, 1.0);
        let glow_w = self.inactive_afterglow.clamp(0.0, 1.0);
        let total = (color_w + glow_w).max(1e-4);
        let blended = mix_rgba(base, afterglow, glow_w / total, InterpolationSpace::Srgb);
        let alpha = ((1.0 - self.inactive_blur.clamp(0.0, 1.0)) * 255.0).round().clamp(0.0, 255.0) as u8;
        blended.with_alpha(alpha)
    }
}

/// Level-1 (seed) overrides applied *before* full `ExtendedPalette` derivation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SeedPaletteInput {
    pub bg: Option<Rgba8>,
    pub text: Option<Rgba8>,
    pub accent: Option<Rgba8>,
    pub light: Option<bool>,
    pub blend_space: Option<InterpolationSpace>,
}

impl SeedPaletteInput {
    /// Applies seed overrides to a base `Pal`, re-deriving intermediate stops when `bg` or `text` changed.
    pub fn apply_to_pal(&self, base: Pal) -> Pal {
        let space = self.blend_space.unwrap_or(InterpolationSpace::Srgb);
        let bg = self.bg.unwrap_or_else(|| Rgba8::from_rgb_u32(base.bg));
        let text = self.text.unwrap_or_else(|| Rgba8::from_rgb_u32(base.text));
        let accent = self.accent.unwrap_or_else(|| Rgba8::from_rgb_u32(base.accent));
        let rederive = self.bg.is_some() || self.text.is_some();
        Pal {
            bg: bg.to_colorref().raw(),
            line: if rederive { mix_rgba(bg, text, 0.12, space).to_colorref().raw() } else { base.line },
            hover: if rederive { mix_rgba(bg, text, 0.07, space).to_colorref().raw() } else { base.hover },
            active: if rederive { mix_rgba(bg, text, 0.12, space).to_colorref().raw() } else { base.active },
            accent: accent.to_colorref().raw(),
            text: text.to_colorref().raw(),
            dim: if rederive { mix_rgba(bg, text, 0.55, space).to_colorref().raw() } else { base.dim },
        }
    }
}

/// Level-2 (leaf) overrides applied *after* `ExtendedPalette` derivation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LeafPaletteOverrides {
    pub window_client: Option<Rgba8>,
    pub dialog_surface: Option<Rgba8>,
    pub elevated_pane: Option<Rgba8>,
    pub card_default: Option<Rgba8>,
    pub control_rest: Option<Rgba8>,
    pub control_hover: Option<Rgba8>,
    pub control_pressed: Option<Rgba8>,
    pub stroke_default: Option<Rgba8>,
    pub divider: Option<Rgba8>,
    pub text_primary: Option<Rgba8>,
    pub text_secondary: Option<Rgba8>,
    pub text_disabled: Option<Rgba8>,
    pub on_accent: Option<Rgba8>,
    pub titlebar_active_bg: Option<Rgba8>,
    pub titlebar_active_fg: Option<Rgba8>,
    pub titlebar_inactive_bg: Option<Rgba8>,
    pub titlebar_inactive_fg: Option<Rgba8>,
    pub close_hover_bg: Option<Rgba8>,
    pub semantic_success: Option<Rgba8>,
    pub semantic_warning: Option<Rgba8>,
    pub semantic_error: Option<Rgba8>,
}

impl LeafPaletteOverrides {
    /// Applies any explicitly set leaf tokens on top of a derived `ExtendedPalette`.
    pub fn apply(&self, out: &mut ExtendedPalette) {
        macro_rules! set_opt {
            ($($field:ident),* $(,)?) => {
                $(if let Some(v) = self.$field { out.$field = v; })*
            };
        }
        set_opt!(
            window_client, dialog_surface, elevated_pane, card_default,
            control_rest, control_hover, control_pressed, stroke_default, divider,
            text_primary, text_secondary, text_disabled, on_accent,
            titlebar_active_bg, titlebar_active_fg, titlebar_inactive_bg, titlebar_inactive_fg,
            close_hover_bg, semantic_success, semantic_warning, semantic_error,
        );
    }
}
