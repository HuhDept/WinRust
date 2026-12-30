//! Verified classic Windows era profiles (XP through Windows 11) and historical sub-variants.
//!
//! Pure data module with zero Win32 dependencies and zero `Style::*` coupling.
//! Keeps taskbar surface colours cleanly separated from window titlebar colours so eras like
//! Windows 8.1 can pair a dark translucent taskbar with sky-blue (`#70AEE8`) window titlebars.

mod palettes;
mod specs;
mod hc_presets;

pub use hc_presets::{HighContrastPreset, HcPalette, hc_palette};

use crate::{
    motion::MotionPolicy,
    style::{
        BarSurfaceKind,
        color::ExtendedPalette,
        typography::TypeScale,
    },
    ui_metrics::GeometrySpec,
};

/// Historical Windows visual era.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClassicEra {
    WinXp,
    Win7,
    Win8,
    Win81,
    Win10,
    Win11,
}

/// Verified colour/material sub-variant within a `ClassicEra`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EraVariant {
    // Windows XP
    XpLunaBlue,
    XpLunaOlive,
    XpLunaSilver,
    XpRoyale,
    XpZune,
    // Windows 7
    Win7AeroGlass,
    Win7AeroOpaque,
    Win7AeroBasic,
    // Windows 8
    Win8Metro,
    // Windows 8.1
    Win81Modern,
    // Windows 10
    Win10FluentDark,
    Win10FluentLight,
    // Windows 11
    Win11FluentLight,
    Win11FluentDark,
    Win11HcAquatic,
    Win11HcDesert,
    Win11HcDusk,
    Win11HcNightSky,
}

pub const ALL_VARIANTS: [EraVariant; 18] = [
    EraVariant::XpLunaBlue,
    EraVariant::XpLunaOlive,
    EraVariant::XpLunaSilver,
    EraVariant::XpRoyale,
    EraVariant::XpZune,
    EraVariant::Win7AeroGlass,
    EraVariant::Win7AeroOpaque,
    EraVariant::Win7AeroBasic,
    EraVariant::Win8Metro,
    EraVariant::Win81Modern,
    EraVariant::Win10FluentDark,
    EraVariant::Win10FluentLight,
    EraVariant::Win11FluentLight,
    EraVariant::Win11FluentDark,
    EraVariant::Win11HcAquatic,
    EraVariant::Win11HcDesert,
    EraVariant::Win11HcDusk,
    EraVariant::Win11HcNightSky,
];

const XP_VARIANTS: &[EraVariant] = &[
    EraVariant::XpLunaBlue,
    EraVariant::XpLunaOlive,
    EraVariant::XpLunaSilver,
    EraVariant::XpRoyale,
    EraVariant::XpZune,
];
const WIN7_VARIANTS: &[EraVariant] = &[
    EraVariant::Win7AeroGlass,
    EraVariant::Win7AeroOpaque,
    EraVariant::Win7AeroBasic,
];
const WIN8_VARIANTS: &[EraVariant] = &[EraVariant::Win8Metro];
const WIN81_VARIANTS: &[EraVariant] = &[EraVariant::Win81Modern];
const WIN10_VARIANTS: &[EraVariant] = &[EraVariant::Win10FluentDark, EraVariant::Win10FluentLight];
const WIN11_VARIANTS: &[EraVariant] = &[
    EraVariant::Win11FluentLight,
    EraVariant::Win11FluentDark,
    EraVariant::Win11HcAquatic,
    EraVariant::Win11HcDesert,
    EraVariant::Win11HcDusk,
    EraVariant::Win11HcNightSky,
];

impl EraVariant {
    /// Returns the parent `ClassicEra` for this sub-variant.
    pub const fn era(self) -> ClassicEra {
        match self {
            Self::XpLunaBlue | Self::XpLunaOlive | Self::XpLunaSilver | Self::XpRoyale | Self::XpZune => ClassicEra::WinXp,
            Self::Win7AeroGlass | Self::Win7AeroOpaque | Self::Win7AeroBasic => ClassicEra::Win7,
            Self::Win8Metro => ClassicEra::Win8,
            Self::Win81Modern => ClassicEra::Win81,
            Self::Win10FluentDark | Self::Win10FluentLight => ClassicEra::Win10,
            Self::Win11FluentLight
            | Self::Win11FluentDark
            | Self::Win11HcAquatic
            | Self::Win11HcDesert
            | Self::Win11HcDusk
            | Self::Win11HcNightSky => ClassicEra::Win11,
        }
    }

    /// Returns the canonical default sub-variant for `era`.
    pub const fn default_for(era: ClassicEra) -> Self {
        match era {
            ClassicEra::WinXp => Self::XpLunaBlue,
            ClassicEra::Win7 => Self::Win7AeroGlass,
            ClassicEra::Win8 => Self::Win8Metro,
            ClassicEra::Win81 => Self::Win81Modern,
            ClassicEra::Win10 => Self::Win10FluentDark,
            ClassicEra::Win11 => Self::Win11FluentLight,
        }
    }

    /// The taskbar surface this era variant renders on.
    pub const fn bar_surface(self) -> BarSurfaceKind {
        match self {
            Self::XpLunaBlue | Self::XpLunaOlive | Self::XpLunaSilver | Self::XpRoyale | Self::XpZune => BarSurfaceKind::WinXpLuna,
            Self::Win7AeroGlass | Self::Win7AeroOpaque | Self::Win7AeroBasic => BarSurfaceKind::Win7Aero,
            Self::Win8Metro | Self::Win81Modern => BarSurfaceKind::Solid,
            Self::Win10FluentDark | Self::Win10FluentLight | Self::Win11FluentLight | Self::Win11FluentDark => BarSurfaceKind::Frosted,
            Self::Win11HcAquatic | Self::Win11HcDesert | Self::Win11HcDusk | Self::Win11HcNightSky => BarSurfaceKind::Solid,
        }
    }

    /// Returns all supported sub-variants belonging to `era`.
    pub const fn variants_for(era: ClassicEra) -> &'static [Self] {
        match era {
            ClassicEra::WinXp => XP_VARIANTS,
            ClassicEra::Win7 => WIN7_VARIANTS,
            ClassicEra::Win8 => WIN8_VARIANTS,
            ClassicEra::Win81 => WIN81_VARIANTS,
            ClassicEra::Win10 => WIN10_VARIANTS,
            ClassicEra::Win11 => WIN11_VARIANTS,
        }
    }

    /// Returns the stable lowercase slug persisted in `overrides.txt`.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::XpLunaBlue => "xp-luna-blue",
            Self::XpLunaOlive => "xp-luna-olive",
            Self::XpLunaSilver => "xp-luna-silver",
            Self::XpRoyale => "xp-royale",
            Self::XpZune => "xp-zune",
            Self::Win7AeroGlass => "win7-aero-glass",
            Self::Win7AeroOpaque => "win7-aero-opaque",
            Self::Win7AeroBasic => "win7-aero-basic",
            Self::Win8Metro => "win8-metro",
            Self::Win81Modern => "win81-modern",
            Self::Win10FluentDark => "win10-fluent-dark",
            Self::Win10FluentLight => "win10-fluent-light",
            Self::Win11FluentLight => "win11-fluent-light",
            Self::Win11FluentDark => "win11-fluent-dark",
            Self::Win11HcAquatic => "win11-hc-aquatic",
            Self::Win11HcDesert => "win11-hc-desert",
            Self::Win11HcDusk => "win11-hc-dusk",
            Self::Win11HcNightSky => "win11-hc-night-sky",
        }
    }

    /// Parses a persisted slug (trimmed, ASCII case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        let needle = s.trim();
        ALL_VARIANTS.into_iter().find(|v| v.slug().eq_ignore_ascii_case(needle))
    }

    /// Returns `true` for the four Windows 11 High Contrast preview variants.
    pub const fn is_high_contrast_preview(self) -> bool {
        matches!(
            self,
            Self::Win11HcAquatic | Self::Win11HcDesert | Self::Win11HcDusk | Self::Win11HcNightSky
        )
    }
}

/// Complete resolved visual profile for a specific classic Windows era sub-variant.
#[derive(Clone, PartialEq, Debug)]
pub struct ClassicEraProfile {
    pub era: ClassicEra,
    pub variant: EraVariant,
    pub palette: ExtendedPalette,
    pub geometry: GeometrySpec,
    pub type_scale: TypeScale,
    pub motion: MotionPolicy,
}

/// Builds the complete verified `ClassicEraProfile` for `variant`.
pub fn profile_for_variant(variant: EraVariant) -> ClassicEraProfile {
    let era = variant.era();
    ClassicEraProfile {
        era,
        variant,
        palette: palettes::palette_for(variant),
        geometry: specs::geometry_for(variant),
        type_scale: specs::type_scale_for(variant),
        motion: specs::motion_for(variant),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{
        UserOverrides,
        color::{ContrastClass, Rgba8, SrgbPremul8, check_pair, contrast_ratio, worst_case_on_material},
        overrides_codec::{parse_overrides, serialize_overrides},
    };

    #[test]
    fn wcag_audit_all_18_era_variants() {
        for variant in ALL_VARIANTS {
            let prof = profile_for_variant(variant);
            let p = &prof.palette;
            let base_class = if variant.is_high_contrast_preview() {
                ContrastClass::HighContrastPreview
            } else {
                ContrastClass::PrimaryActiveSemantic
            };

            let r_client = check_pair(p.text_primary, p.window_client, base_class);
            assert!(r_client.is_ok(), "{variant:?} text_primary on window_client: {r_client:?}");

            let r_dialog = check_pair(p.text_primary, p.dialog_surface, base_class);
            assert!(r_dialog.is_ok(), "{variant:?} text_primary on dialog_surface: {r_dialog:?}");

            let sec_flat = if p.text_secondary.a < 255 {
                SrgbPremul8::from_rgba(p.text_secondary).over_opaque(p.window_client.with_alpha(255))
            } else {
                p.text_secondary
            };
            let r_sec = check_pair(sec_flat, p.window_client, base_class);
            assert!(r_sec.is_ok(), "{variant:?} text_secondary on window_client: {r_sec:?}");

            let r_acc = check_pair(p.on_accent, p.accent_ramp.base, ContrastClass::PrimaryActiveSemantic);
            assert!(r_acc.is_ok(), "{variant:?} on_accent on accent: {r_acc:?}");

            // Taskbar foreground on taskbar background (worst-case over #000/#FFF when translucent).
            let tb_ratio = if p.taskbar_bg.a < 255 {
                let min_op = p.taskbar_bg.a as f32 / 255.0;
                worst_case_on_material(p.taskbar_fg, p.taskbar_bg, min_op)
            } else {
                contrast_ratio(p.taskbar_fg, p.taskbar_bg)
            };
            assert!(tb_ratio >= base_class.min_ratio(), "{variant:?} taskbar_fg on taskbar_bg: {tb_ratio:.2}");

            // Titlebar active foreground on titlebar active background.
            let title_class = if variant == EraVariant::Win7AeroGlass {
                ContrastClass::AeroTitleWithGlow
            } else {
                base_class
            };
            let r_title = check_pair(p.titlebar_active_fg, p.titlebar_active_bg, title_class);
            assert!(r_title.is_ok(), "{variant:?} titlebar_active_fg on titlebar_active_bg: {r_title:?}");
        }
    }

    #[test]
    fn win8_metro_palette_matches_verified_tokens() {
        let prof = profile_for_variant(EraVariant::Win8Metro);
        let p = &prof.palette;
        assert_eq!(p.taskbar_bg, Rgba8::new(0x1B, 0x1F, 0x26, 224));
        assert_eq!(p.taskbar_systray_bg, Rgba8::new(0x17, 0x1B, 0x21, 236));
        assert_eq!(p.taskbar_fg, Rgba8::opaque(255, 255, 255));
        assert_eq!(p.window_client, Rgba8::opaque(255, 255, 255));
        assert_eq!(p.dialog_surface, Rgba8::opaque(0xF0, 0xF0, 0xF0));
        assert_eq!(p.titlebar_active_bg, Rgba8::opaque(0x20, 0x6B, 0xE6));
        assert_eq!(p.titlebar_active_fg, Rgba8::opaque(255, 255, 255));
        assert_eq!(p.close_default_bg, Rgba8::opaque(0xC7, 0x50, 0x50));
        assert_eq!(p.close_hover_bg, Rgba8::opaque(0xE0, 0x43, 0x43));
    }

    #[test]
    fn win81_modern_separates_dark_taskbar_and_sky_blue_titlebar() {
        let prof = profile_for_variant(EraVariant::Win81Modern);
        let p = &prof.palette;
        assert_eq!(p.taskbar_bg, Rgba8::new(24, 28, 34, 220));
        assert_eq!(p.taskbar_fg, Rgba8::opaque(255, 255, 255));
        assert_eq!(p.taskbar_start_btn_bg, Rgba8::opaque(255, 255, 255));
        assert_eq!(p.taskbar_btn_border, Rgba8::new(255, 255, 255, 36));
        assert_eq!(p.titlebar_active_bg, Rgba8::opaque(0x70, 0xAE, 0xE8));
        assert_eq!(p.titlebar_active_fg, Rgba8::opaque(0x10, 0x18, 0x22));
        assert_eq!(p.titlebar_inactive_bg, Rgba8::opaque(0xEB, 0xEB, 0xEB));
        assert!(check_pair(p.titlebar_active_fg, p.titlebar_active_bg, ContrastClass::PrimaryActiveSemantic).is_ok());
        assert_eq!(prof.geometry.base_grid_dip, 5);
        assert_eq!(prof.geometry.window_radius_top_dip, 0);
        assert_eq!(prof.geometry.caption_btn_std_dip, (26, 20));
        assert_eq!(prof.geometry.caption_btn_close_dip, (45, 20));
        assert_eq!(prof.motion.enter.duration_ms, 367);
    }

    #[test]
    fn win11_dark_card_default_composites_to_exact_2b2b2b() {
        let prof = profile_for_variant(EraVariant::Win11FluentDark);
        let p = &prof.palette;
        assert_eq!(p.window_client, Rgba8::opaque(0x20, 0x20, 0x20));
        assert_eq!(p.card_default, Rgba8::new(255, 255, 255, 13));
        let composed = SrgbPremul8::from_rgba(p.card_default).over_opaque(p.window_client);
        assert_eq!(composed, Rgba8::opaque(0x2B, 0x2B, 0x2B));
        // Translucent stroke/hover/dim must composite cleanly into to_pal() instead of stripping alpha to pure white/black.
        let dark_pal = p.to_pal();
        assert_ne!(dark_pal.line, crate::style::rgb(255, 255, 255));
        assert_ne!(dark_pal.hover, crate::style::rgb(255, 255, 255));
        let light_pal = profile_for_variant(EraVariant::Win11FluentLight).palette.to_pal();
        assert_ne!(light_pal.line, crate::style::rgb(0, 0, 0));
        assert_ne!(light_pal.dim, crate::style::rgb(0, 0, 0));
        // Switching to a dark/light explicit variant updates ResolvedTheme.light polarity automatically.
        let empty = UserOverrides::default();
        let ov_dark = UserOverrides { era_variant: Some(EraVariant::Win11FluentDark), ..Default::default() };
        assert!(!crate::style::resolve(crate::style::Style::Win11Classic, &empty, &ov_dark, true).light);
        let ov_light = UserOverrides { era_variant: Some(EraVariant::Win10FluentLight), ..Default::default() };
        assert!(crate::style::resolve(crate::style::Style::Win10Classic, &empty, &ov_light, true).light);
    }

    #[test]
    fn slug_parse_and_overrides_codec_round_trip() {
        for variant in ALL_VARIANTS {
            assert_eq!(EraVariant::parse(variant.slug()), Some(variant));
            assert_eq!(EraVariant::parse(&variant.slug().to_ascii_uppercase()), Some(variant));
            assert!(EraVariant::variants_for(variant.era()).contains(&variant));
        }
        assert_eq!(EraVariant::parse("nonexistent"), None);

        for variant in [EraVariant::Win81Modern, EraVariant::XpZune, EraVariant::Win11HcNightSky] {
            let ov = UserOverrides { era_variant: Some(variant), ..Default::default() };
            let text = serialize_overrides(&ov);
            assert!(text.contains(&format!("era_variant={}", variant.slug())));
            assert_eq!(parse_overrides(&text), ov);
        }
    }
}
