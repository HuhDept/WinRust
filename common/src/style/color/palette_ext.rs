//! Full semantic palette (`ExtendedPalette`) derived purely from declarative capabilities.
//!
//! Never matches on `Style::*` variants so every preset and user override flows through one path.

use super::{
    AccentRamp, CompositeAlphaSpace, InterpolationSpace, LeafPaletteOverrides, Rgba8,
    SeedPaletteInput, mix_rgba,
};
use crate::style::{
    BarSurfaceKind, CardAnchor, ChromeKind, OnAccentMode, Pal,
    sys_ctx::SystemHighContrastPalette,
};

const WHITE: Rgba8 = Rgba8::opaque(255, 255, 255);

/// Complete semantic colour token set for surfaces, controls, text, chrome, and status indicators.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExtendedPalette {
    // Surfaces
    pub window_client: Rgba8,
    pub dialog_surface: Rgba8,
    pub elevated_pane: Rgba8,
    pub layer_default: Rgba8,
    pub card_default: Rgba8,
    pub smoke_scrim: Rgba8,
    // Controls
    pub control_rest: Rgba8,
    pub control_hover: Rgba8,
    pub control_pressed: Rgba8,
    pub control_disabled: Rgba8,
    pub subtle_hover: Rgba8,
    pub subtle_pressed: Rgba8,
    pub stroke_default: Rgba8,
    pub stroke_secondary: Rgba8,
    pub divider: Rgba8,
    // Text
    pub text_primary: Rgba8,
    pub text_secondary: Rgba8,
    pub text_tertiary: Rgba8,
    pub text_disabled: Rgba8,
    pub on_accent: Rgba8,
    // Titlebar (active & inactive)
    pub titlebar_active_bg: Rgba8,
    pub titlebar_active_fg: Rgba8,
    pub titlebar_inactive_bg: Rgba8,
    pub titlebar_inactive_fg: Rgba8,
    // Taskbar (separate surface from window titlebar)
    pub taskbar_bg: Rgba8,
    pub taskbar_fg: Rgba8,
    pub taskbar_systray_bg: Rgba8,
    pub taskbar_start_btn_bg: Rgba8,
    pub taskbar_btn_border: Rgba8,
    // Close button
    pub close_default_bg: Rgba8,
    pub close_hover_bg: Rgba8,
    pub close_pressed_bg: Rgba8,
    pub close_hover_glow: Rgba8,
    // Theme-aware semantics
    pub semantic_success: Rgba8,
    pub semantic_success_bg: Rgba8,
    pub semantic_info: Rgba8,
    pub semantic_warning: Rgba8,
    pub semantic_warning_bg: Rgba8,
    pub semantic_error: Rgba8,
    pub semantic_error_bg: Rgba8,
    // Ramp & colour-space metadata
    pub accent_ramp: AccentRamp,
    pub blend_space: InterpolationSpace,
    pub composite_space: CompositeAlphaSpace,
}

fn is_dark_accent(c: Rgba8) -> bool {
    (c.r as u32) * 299 + (c.g as u32) * 587 + (c.b as u32) * 114 < 90_000
}

fn semantic_tokens(light: bool) -> (Rgba8, Rgba8, Rgba8, Rgba8, Rgba8, Rgba8, Rgba8) {
    if light {
        (
            Rgba8::opaque(11, 106, 11), Rgba8::opaque(223, 246, 221),
            Rgba8::opaque(0, 95, 184),
            Rgba8::opaque(138, 80, 0), Rgba8::opaque(255, 244, 206),
            Rgba8::opaque(180, 35, 24), Rgba8::opaque(253, 231, 233),
        )
    } else {
        (
            Rgba8::opaque(108, 203, 95), Rgba8::opaque(34, 54, 30),
            Rgba8::opaque(96, 205, 255),
            Rgba8::opaque(252, 225, 0), Rgba8::opaque(62, 50, 18),
            Rgba8::opaque(255, 153, 164), Rgba8::opaque(68, 35, 38),
        )
    }
}

impl ExtendedPalette {
    /// Derives a full `ExtendedPalette` from a base `Pal` and declarative capabilities.
    pub fn derive_from(
        pal: Pal,
        light: bool,
        on_accent_mode: OnAccentMode,
        card_anchor: CardAnchor,
        bar_surface: BarSurfaceKind,
        window_chrome: ChromeKind,
    ) -> Self {
        let blend_space = InterpolationSpace::Srgb;
        let composite_space = CompositeAlphaSpace::SrgbPremul;
        let window_client = Rgba8::from_rgb_u32(pal.bg);
        let stroke_default = Rgba8::from_rgb_u32(pal.line);
        let control_hover = Rgba8::from_rgb_u32(pal.hover);
        let control_pressed = Rgba8::from_rgb_u32(pal.active);
        let accent = Rgba8::from_rgb_u32(pal.accent);
        let text_primary = Rgba8::from_rgb_u32(pal.text);
        let text_secondary = Rgba8::from_rgb_u32(pal.dim);

        let accent_ramp = AccentRamp::derive(accent, blend_space);
        let card_default = match card_anchor {
            CardAnchor::PureWhite => WHITE,
            CardAnchor::MixBgText => mix_rgba(window_client, text_primary, 0.06, blend_space),
        };
        let dialog_surface = if light {
            mix_rgba(window_client, WHITE, 0.50, blend_space)
        } else {
            mix_rgba(window_client, text_primary, 0.04, blend_space)
        };
        let elevated_pane = mix_rgba(card_default, if light { WHITE } else { text_primary }, 0.06, blend_space);
        let layer_default = mix_rgba(window_client, card_default, 0.60, blend_space);
        let smoke_scrim = Rgba8::new(0, 0, 0, if light { 77 } else { 115 });

        let control_rest = card_default;
        let control_disabled = mix_rgba(window_client, control_rest, 0.50, blend_space);
        let (subtle_hover, subtle_pressed) = if light {
            (Rgba8::new(0, 0, 0, 10), Rgba8::new(0, 0, 0, 6))
        } else {
            (Rgba8::new(255, 255, 255, 15), Rgba8::new(255, 255, 255, 10))
        };
        let stroke_secondary = mix_rgba(window_client, stroke_default, 0.55, blend_space);
        let divider = mix_rgba(window_client, stroke_default, 0.72, blend_space);
        let text_tertiary = mix_rgba(window_client, text_primary, 0.44, blend_space);
        let text_disabled = mix_rgba(window_client, text_primary, 0.36, blend_space);
        let on_accent = match on_accent_mode {
            OnAccentMode::AlwaysWhite => WHITE,
            OnAccentMode::AlwaysBg => window_client,
            OnAccentMode::Auto => if light || is_dark_accent(accent) { WHITE } else { window_client },
        };

        let (titlebar_active_bg, titlebar_active_fg, titlebar_inactive_bg, titlebar_inactive_fg) =
            match (window_chrome, bar_surface) {
                (ChromeKind::Win98Bevel | ChromeKind::WinXpLuna, _) => (accent, WHITE, stroke_default, Rgba8::opaque(212, 208, 200)),
                (ChromeKind::Win7Gloss, _) | (_, BarSurfaceKind::Win7Aero) => (
                    mix_rgba(window_client, accent, 0.30, blend_space),
                    text_primary,
                    mix_rgba(window_client, stroke_default, 0.45, blend_space),
                    text_secondary,
                ),
                _ => (
                    window_client,
                    text_primary,
                    mix_rgba(window_client, stroke_default, 0.20, blend_space),
                    text_secondary,
                ),
            };

        let close_default_bg = if window_chrome == ChromeKind::Win98Bevel { control_rest } else { Rgba8::new(0, 0, 0, 0) };
        let (semantic_success, semantic_success_bg, semantic_info, semantic_warning, semantic_warning_bg, semantic_error, semantic_error_bg) =
            semantic_tokens(light);

        let taskbar_bg = window_client;
        let taskbar_fg = text_primary;
        let taskbar_systray_bg = dialog_surface;
        let taskbar_start_btn_bg = control_rest;
        let taskbar_btn_border = stroke_default;

        Self {
            window_client, dialog_surface, elevated_pane, layer_default, card_default, smoke_scrim,
            control_rest, control_hover, control_pressed, control_disabled,
            subtle_hover, subtle_pressed, stroke_default, stroke_secondary, divider,
            text_primary, text_secondary, text_tertiary, text_disabled, on_accent,
            titlebar_active_bg, titlebar_active_fg, titlebar_inactive_bg, titlebar_inactive_fg,
            taskbar_bg, taskbar_fg, taskbar_systray_bg, taskbar_start_btn_bg, taskbar_btn_border,
            close_default_bg,
            close_hover_bg: Rgba8::opaque(196, 43, 28),
            close_pressed_bg: Rgba8::opaque(178, 39, 25),
            close_hover_glow: Rgba8::new(232, 17, 35, 160),
            semantic_success, semantic_success_bg, semantic_info,
            semantic_warning, semantic_warning_bg, semantic_error, semantic_error_bg,
            accent_ramp, blend_space, composite_space,
        }
    }

    /// Two-level derivation: applies `seed` overrides -> derives `ExtendedPalette` -> applies `leaf` overrides.
    #[allow(clippy::too_many_arguments)]
    pub fn derive_two_level(
        base_pal: Pal,
        base_light: bool,
        on_accent_mode: OnAccentMode,
        card_anchor: CardAnchor,
        bar_surface: BarSurfaceKind,
        window_chrome: ChromeKind,
        seed: &SeedPaletteInput,
        leaf: &LeafPaletteOverrides,
    ) -> Self {
        let seeded_pal = seed.apply_to_pal(base_pal);
        let light = seed.light.unwrap_or(base_light);
        let mut out = Self::derive_from(seeded_pal, light, on_accent_mode, card_anchor, bar_surface, window_chrome);
        if let Some(space) = seed.blend_space {
            out.blend_space = space;
            out.accent_ramp = AccentRamp::derive(Rgba8::from_rgb_u32(seeded_pal.accent), space);
        }
        leaf.apply(&mut out);
        out
    }

    /// Builds a Tier-0 High Contrast `ExtendedPalette` strictly from live Windows `GetSysColor` values.
    pub fn from_system_high_contrast(hc: SystemHighContrastPalette) -> Self {
        let (window, window_text) = (hc.window.to_rgba8(), hc.window_text.to_rgba8());
        let (highlight, highlight_text) = (hc.highlight.to_rgba8(), hc.highlight_text.to_rgba8());
        let (gray_text, btn_face, btn_text, hotlight) = (
            hc.gray_text.to_rgba8(), hc.btn_face.to_rgba8(), hc.btn_text.to_rgba8(), hc.hotlight.to_rgba8(),
        );
        Self {
            window_client: window, dialog_surface: window, elevated_pane: btn_face,
            layer_default: window, card_default: btn_face, smoke_scrim: Rgba8::new(0, 0, 0, 200),
            control_rest: btn_face, control_hover: highlight, control_pressed: highlight,
            control_disabled: btn_face, subtle_hover: highlight, subtle_pressed: highlight,
            stroke_default: window_text, stroke_secondary: gray_text, divider: window_text,
            text_primary: window_text, text_secondary: window_text, text_tertiary: gray_text,
            text_disabled: gray_text, on_accent: highlight_text,
            titlebar_active_bg: highlight, titlebar_active_fg: highlight_text,
            titlebar_inactive_bg: window, titlebar_inactive_fg: gray_text,
            taskbar_bg: btn_face, taskbar_fg: btn_text, taskbar_systray_bg: btn_face,
            taskbar_start_btn_bg: btn_face, taskbar_btn_border: btn_text,
            close_default_bg: btn_face, close_hover_bg: highlight,
            close_pressed_bg: highlight, close_hover_glow: Rgba8::new(0, 0, 0, 0),
            semantic_success: hotlight, semantic_success_bg: window, semantic_info: hotlight,
            semantic_warning: hotlight, semantic_warning_bg: window,
            semantic_error: highlight, semantic_error_bg: window,
            accent_ramp: AccentRamp::derive(highlight, InterpolationSpace::Srgb),
            blend_space: InterpolationSpace::Srgb,
            composite_space: CompositeAlphaSpace::SrgbPremul,
        }
    }

    /// Projects back to the legacy 7-slot GDI `Pal` for full backwards compatibility,
    /// compositing translucent tokens over `window_client` so alpha is never silently dropped.
    pub fn to_pal(&self) -> Pal {
        let base = self.window_client.with_alpha(255);
        let flat = |c: Rgba8| {
            let eff = if c.a == 255 { c } else { super::SrgbPremul8::from_rgba(c).over_opaque(base) };
            eff.to_colorref().raw()
        };
        Pal {
            bg: base.to_colorref().raw(),
            line: flat(self.stroke_default),
            hover: flat(self.control_hover),
            active: flat(self.control_pressed),
            accent: self.accent_ramp.base.to_colorref().raw(),
            text: flat(self.text_primary),
            dim: flat(self.text_secondary),
        }
    }
}
