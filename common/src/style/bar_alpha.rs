//! Single owner of the taskbar's alpha: the era bar token, the user's opacity percent, the
//! atmosphere transparency, and the degraded-tier Aero Glass opaque fallback.
use super::{BarSurfaceKind, MaterialTier, ResolvedTheme, atmos};
use super::era_variants::EraVariant;

/// Win7 Aero Glass taskbar token alpha (the verified `taskbar_bg` alpha).
const AERO_GLASS_TOKEN_ALPHA: u8 = 205;

/// `true` for the Win7 Aero Glass surface, excluding the opaque/basic Win7 variants.
pub fn is_aero_glass(r: &ResolvedTheme) -> bool {
    r.bar_surface == BarSurfaceKind::Win7Aero
        && !matches!(r.era_variant, Some(EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic))
}

/// The bar's alpha token (`0..=255`): 205 for Win7 Aero Glass, 255 for every other surface.
pub fn bar_token_alpha(r: &ResolvedTheme) -> u8 {
    if is_aero_glass(r) { AERO_GLASS_TOKEN_ALPHA } else { 255 }
}

/// Alpha (`0..=255`) of the bar's background for `r` at a material tier and atmosphere transparency.
///
/// One attenuation only: the token scaled by the user's opacity percent (`max(1, round(token * pct / 100))`),
/// then scaled by `(100 - transparency) / 100`; 255 when Aero Glass runs outside the GPU tier, unless the
/// user set bar opacity explicitly.
pub fn bar_alpha_with_transparency(
    r: &ResolvedTheme,
    tier: MaterialTier,
    transparency: u8,
    has_opacity_override: bool,
) -> u8 {
    let pct = u32::from(r.bar_opacity.min(100));
    let token = u32::from(bar_token_alpha(r));
    let scaled = ((token * pct + 50) / 100).max(1);
    let keep = 100 - u32::from(transparency.min(35));
    let mut a = ((scaled * keep + 50) / 100) as u8;
    if is_aero_glass(r) && tier != MaterialTier::Tier2GpuHw && !has_opacity_override {
        a = 255;
    }
    a
}

/// Alpha of the bar's background, using the atmosphere transparency when an atmosphere is active.
pub fn bar_alpha(r: &ResolvedTheme, tier: MaterialTier, has_opacity_override: bool) -> u8 {
    let transparency = if atmos::current().is_some() { atmos::config().transparency } else { 0 };
    bar_alpha_with_transparency(r, tier, transparency, has_opacity_override)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Style, UserOverrides, resolve};

    fn resolved(style: Style, user: &UserOverrides) -> ResolvedTheme {
        resolve(style, &UserOverrides::default(), user, true)
    }

    #[test]
    fn aero_era_projects_win7_aero_surface_and_single_attenuation() {
        // Explicit Win7 Aero Glass era on a non-classic style projects the Aero bar surface.
        let ov = UserOverrides { era_variant: Some(EraVariant::Win7AeroGlass), ..Default::default() };
        let r = resolved(Style::Normal, &ov);
        assert_eq!(r.bar_surface, BarSurfaceKind::Win7Aero);
        assert_eq!(bar_token_alpha(&r), 205);
        // Token 205 at the preset's 100 % opacity is 205.
        assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier2GpuHw, 0, false), 205);
    }

    #[test]
    fn win7_76_percent_of_token_205_is_156_not_193() {
        let r = resolved(Style::Win7, &UserOverrides::default());
        assert_eq!(r.bar_surface, BarSurfaceKind::Win7Aero);
        assert_eq!(r.bar_opacity, 76);
        assert_eq!(bar_token_alpha(&r), 205);
        assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier2GpuHw, 0, false), 156);
        // Atmosphere transparency 35 %: 156 * 65 % = 101.
        assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier2GpuHw, 35, false), 101);
    }

    #[test]
    fn classic_win7_era_matches_the_win7_preset() {
        let r = resolved(Style::Win7Classic, &UserOverrides::default());
        assert_eq!(r.bar_surface, BarSurfaceKind::Win7Aero);
        assert_eq!(r.era_variant, Some(EraVariant::Win7AeroGlass));
        assert_eq!(r.bar_opacity, 76);
        assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier2GpuHw, 0, false), 156);
    }

    #[test]
    fn aero_glass_falls_back_opaque_off_gpu_tier_unless_overridden() {
        let r = resolved(Style::Win7, &UserOverrides::default());
        assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier1OpaqueGdi, 0, false), 255);
        assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier0HighContrast, 0, false), 255);
        // Explicit user bar opacity is preserved on a degraded tier.
        let ov = UserOverrides { bar_opacity: Some(80), ..Default::default() };
        let ro = resolved(Style::Win7, &ov);
        assert_eq!(bar_alpha_with_transparency(&ro, MaterialTier::Tier1OpaqueGdi, 0, true), 164);
    }

    #[test]
    fn opaque_and_basic_win7_variants_are_not_aero_glass() {
        for variant in [EraVariant::Win7AeroOpaque, EraVariant::Win7AeroBasic] {
            let ov = UserOverrides { era_variant: Some(variant), ..Default::default() };
            let r = resolved(Style::Normal, &ov);
            assert_eq!(r.bar_surface, BarSurfaceKind::Win7Aero);
            assert!(!is_aero_glass(&r));
            assert_eq!(bar_token_alpha(&r), 255);
        }
    }

    #[test]
    fn classic_eras_project_their_bar_surface_unless_overridden() {
        let empty = UserOverrides::default();
        for (style, expected) in [
            (Style::WinXpClassic, BarSurfaceKind::WinXpLuna),
            (Style::Win7Classic, BarSurfaceKind::Win7Aero),
            (Style::Win8Classic, BarSurfaceKind::Solid),
            (Style::Win81Classic, BarSurfaceKind::Solid),
            (Style::Win10Classic, BarSurfaceKind::Frosted),
            (Style::Win11Classic, BarSurfaceKind::Frosted),
        ] {
            let r = resolve(style, &empty, &empty, true);
            assert_eq!(r.bar_surface, expected, "{style:?}");
        }
        // An explicit bar_surface override still beats the era projection, from either override layer.
        let ov = UserOverrides {
            era_variant: Some(EraVariant::Win7AeroGlass),
            bar_surface: Some(BarSurfaceKind::Solid),
            ..Default::default()
        };
        for (saved, user) in [(&empty, &ov), (&ov, &empty)] {
            let r = resolve(Style::Normal, saved, user, true);
            assert_eq!(r.bar_surface, BarSurfaceKind::Solid);
            assert!(!is_aero_glass(&r));
            assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier2GpuHw, 0, false), 255);
        }
    }

    #[test]
    fn non_aero_surfaces_scale_from_the_full_token() {
        let r = resolved(Style::Normal, &UserOverrides::default());
        assert_eq!(bar_token_alpha(&r), 255);
        assert_eq!(bar_alpha_with_transparency(&r, MaterialTier::Tier2GpuHw, 0, false), 255);
        let ov = UserOverrides { bar_opacity: Some(76), ..Default::default() };
        let ro = resolved(Style::Normal, &ov);
        assert_eq!(bar_alpha_with_transparency(&ro, MaterialTier::Tier2GpuHw, 0, false), 194);
    }
}
