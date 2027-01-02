//! Colour engine: strongly-typed colour spaces, sRGB/linear compositing, `ExtendedPalette`, and WCAG validation.

mod blend;
mod contrast_remap;
mod palette_ext;
mod types;
mod wcag;

pub use blend::{AccentRamp, AeroBalances, LeafPaletteOverrides, SeedPaletteInput, mix_rgba};
pub use contrast_remap::{remap_accent_for_contrast, remap_accent_on_translucent};
pub use palette_ext::ExtendedPalette;
pub use types::{
    ArgbU32, ColorRef, CompositeAlphaSpace, InterpolationSpace, LinearPremulF32, Rgba8,
    SrgbPremul8, linear_to_srgb_u8, premul_channel, srgb_u8_to_linear,
};
pub use wcag::{ContrastClass, check_pair, contrast_ratio, relative_luminance, worst_case_on_material};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{ALL, PALS, presets::preset_for, rgb};

    /// Mandatory C2/C3 math regression: translucent white token `alpha=13` (~5.1%) over `#202020`
    /// MUST yield exact `#2B2B2B` (`43, 43, 43`) in `SrgbPremul8`, whereas `LinearPremulF32` washes
    /// dark mode out to `>= 65`, proving why sRGB-encoded UI tokens must not be composited linearly.
    #[test]
    fn c2_c3_srgb_premul_vs_linear_dark_mode_regression() {
        let token = Rgba8::new(255, 255, 255, 13);
        let dark_bg = Rgba8::opaque(32, 32, 32);

        let srgb_out = SrgbPremul8::from_rgba(token).over_opaque(dark_bg);
        assert_eq!(srgb_out, Rgba8::opaque(43, 43, 43), "SrgbPremul8 must produce exact #2B2B2B");

        let lin_out = LinearPremulF32::from_straight(token)
            .over(LinearPremulF32::from_straight(dark_bg))
            .to_rgba8_srgb();
        assert!(
            lin_out.r >= 65 && lin_out.g >= 65 && lin_out.b >= 65,
            "LinearPremulF32 must wash out dark mode (>= 65), got {lin_out:?}"
        );
    }

    #[test]
    fn argb_colorref_channel_order_and_flatten_on() {
        let c = Rgba8::new(0x12, 0x34, 0x56, 0x80);
        let argb = ArgbU32::from_rgba(c);
        assert_eq!(argb.raw(), 0x8012_3456);

        let cr = argb.to_colorref_opaque();
        assert_eq!(cr.raw(), 0x0056_3412, "ColorRef must swap R and B into 0x00BBGGRR");
        assert_eq!(cr.raw(), rgb(0x12, 0x34, 0x56));
        assert_eq!(cr.to_rgba8(), Rgba8::opaque(0x12, 0x34, 0x56));
        assert_eq!(cr.to_argb_opaque().raw(), 0xFF12_3456);

        // Flatten translucent white (alpha=13) over #202020 ColorRef -> #2B2B2B ColorRef
        let flattened = SrgbPremul8::from_rgba(Rgba8::new(255, 255, 255, 13))
            .flatten_on(ColorRef::from_rgb(32, 32, 32));
        assert_eq!(flattened, ColorRef::from_rgb(43, 43, 43));

        // Hex parsing
        assert_eq!(Rgba8::from_hex_str("#123456"), Some(Rgba8::opaque(0x12, 0x34, 0x56)));
        assert_eq!(Rgba8::from_hex_str("12345680"), Some(Rgba8::new(0x12, 0x34, 0x56, 0x80)));
        assert_eq!(Rgba8::from_hex_str("invalid"), None);
    }

    #[test]
    fn two_level_palette_derivation_seed_then_leaf() {
        let base_pal = PALS[0];
        let seed = SeedPaletteInput {
            bg: Some(Rgba8::opaque(16, 20, 28)),
            accent: Some(Rgba8::opaque(220, 60, 120)),
            blend_space: Some(InterpolationSpace::Linear),
            ..Default::default()
        };
        let leaf = LeafPaletteOverrides {
            card_default: Some(Rgba8::opaque(30, 34, 44)),
            close_hover_bg: Some(Rgba8::opaque(255, 0, 64)),
            ..Default::default()
        };
        let derived = ExtendedPalette::derive_two_level(
            base_pal,
            false,
            crate::style::OnAccentMode::Auto,
            crate::style::CardAnchor::MixBgText,
            crate::style::BarSurfaceKind::Frosted,
            crate::style::ChromeKind::Modern,
            &seed,
            &leaf,
        );
        // Seed propagated into base and ramp
        assert_eq!(derived.window_client, Rgba8::opaque(16, 20, 28));
        assert_eq!(derived.accent_ramp.base, Rgba8::opaque(220, 60, 120));
        assert_eq!(derived.blend_space, InterpolationSpace::Linear);
        // Leaf overrode derived tokens without affecting untouched ones
        assert_eq!(derived.card_default, Rgba8::opaque(30, 34, 44));
        assert_eq!(derived.close_hover_bg, Rgba8::opaque(255, 0, 64));
        // Round-trip projection to legacy Pal
        let proj = derived.to_pal();
        assert_eq!(proj.bg, rgb(16, 20, 28));
        assert_eq!(proj.accent, rgb(220, 60, 120));
    }

    #[test]
    fn wcag_worst_case_on_material_and_all_15_presets() {
        let white = Rgba8::opaque(255, 255, 255);
        let dark_tint = Rgba8::opaque(24, 24, 24);
        let low_op = worst_case_on_material(white, dark_tint, 0.20);
        let high_op = worst_case_on_material(white, dark_tint, 0.90);
        assert!(low_op < 2.0, "low opacity white-on-translucent must fail worst case: {low_op}");
        assert!(high_op >= 10.0, "high opacity dark tint must protect white text: {high_op}");

        // Aero title with white glow halo protects dark caption text even over a dark titlebar
        let dark_caption = Rgba8::opaque(16, 16, 16);
        let dark_glass = Rgba8::opaque(20, 30, 45);
        assert!(check_pair(dark_caption, dark_glass, ContrastClass::PrimaryActiveSemantic).is_err());
        assert!(check_pair(dark_caption, dark_glass, ContrastClass::AeroTitleWithGlow).is_ok());

        // Validate all 15 built-in presets
        for style in ALL {
            let p = preset_for(style);
            let ext = ExtendedPalette::derive_from(
                p.palette.base,
                p.palette.light,
                p.palette.on_accent,
                p.palette.card_anchor,
                p.surface.bar_surface,
                p.surface.window_chrome,
            );
            assert!(
                check_pair(ext.text_primary, ext.window_client, ContrastClass::PrimaryActiveSemantic).is_ok(),
                "{style:?} text_primary vs window_client failed WCAG 4.5"
            );
            assert!(
                check_pair(ext.text_disabled, ext.window_client, ContrastClass::DisabledInactivePlaceholder).is_ok(),
                "{style:?} text_disabled vs window_client failed >= 1.3"
            );
            assert!(
                check_pair(ext.semantic_success, ext.semantic_success_bg, ContrastClass::PrimaryActiveSemantic).is_ok(),
                "{style:?} semantic_success vs semantic_success_bg failed WCAG 4.5"
            );
            assert!(
                check_pair(ext.semantic_warning, ext.semantic_warning_bg, ContrastClass::PrimaryActiveSemantic).is_ok(),
                "{style:?} semantic_warning vs semantic_warning_bg failed WCAG 4.5"
            );
            assert!(
                check_pair(ext.semantic_error, ext.semantic_error_bg, ContrastClass::PrimaryActiveSemantic).is_ok(),
                "{style:?} semantic_error vs semantic_error_bg failed WCAG 4.5"
            );
        }
    }
}
