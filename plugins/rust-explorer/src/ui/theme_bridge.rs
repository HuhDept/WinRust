//! Resolves engine theme axes for explorer painters: era chrome, geometry, typography, and the
//! extended palette. Every helper keeps the legacy value when the resolved theme has no era.
use winrust_common::{
    materials::{BackdropRequest, OsBackdropAction, select_os_backdrop},
    style::{self, ChromeKind, ColorRef, CornerMode, EraVariant, MaterialTier, ResolvedTheme, Rgba8, SrgbPremul8, TypographyRole},
};

use super::era::{EraStatusKind, ExplorerEraLayout, ExplorerEraNav, ExplorerEraStatus, ExplorerEraToolbar};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EraChrome {
    pub nav: ExplorerEraNav,
    pub toolbar: ExplorerEraToolbar,
    pub status: ExplorerEraStatus,
}

pub(crate) fn resolve_theme() -> ResolvedTheme {
    style::resolved()
}

pub(crate) fn era_chrome(r: &ResolvedTheme) -> EraChrome {
    match r.era_variant {
        Some(EraVariant::XpLunaBlue | EraVariant::XpLunaOlive | EraVariant::XpLunaSilver | EraVariant::XpRoyale | EraVariant::XpZune) => EraChrome {
            nav: ExplorerEraNav::XpTasksPane,
            toolbar: ExplorerEraToolbar::XpClassicBar,
            status: ExplorerEraStatus::XpSunken,
        },
        Some(EraVariant::Win7AeroGlass | EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic) => EraChrome {
            nav: ExplorerEraNav::Win7AeroNav,
            toolbar: ExplorerEraToolbar::Win7CommandBar,
            status: ExplorerEraStatus::Win7Details,
        },
        Some(EraVariant::Win8Metro | EraVariant::Win81Modern) => EraChrome {
            nav: ExplorerEraNav::Modern,
            toolbar: ExplorerEraToolbar::Win810Ribbon,
            status: ExplorerEraStatus::Win10Flat,
        },
        Some(EraVariant::Win10FluentDark | EraVariant::Win10FluentLight) => EraChrome {
            nav: ExplorerEraNav::Modern,
            toolbar: ExplorerEraToolbar::Win11Minimal,
            status: ExplorerEraStatus::Win10Flat,
        },
        Some(EraVariant::Win11FluentLight | EraVariant::Win11FluentDark | EraVariant::Win11HcAquatic | EraVariant::Win11HcDesert | EraVariant::Win11HcDusk | EraVariant::Win11HcNightSky) | None => EraChrome {
            nav: ExplorerEraNav::Modern,
            toolbar: ExplorerEraToolbar::Win11Minimal,
            status: ExplorerEraStatus::Win11Minimal,
        },
    }
}

pub(crate) fn status_kind(r: &ResolvedTheme) -> EraStatusKind {
    super::era::status_kind_of(era_chrome(r).status)
}

/// Status strip height in DIP for the resolved era; `STATUS_H` for the legacy look.
pub(crate) fn status_h_dip(r: &ResolvedTheme) -> i32 {
    match status_kind(r) {
        EraStatusKind::Win11Minimal => super::STATUS_H,
        kind => super::era::era_status_h(kind),
    }
}

/// Flattens a possibly translucent palette token over the window surface, like `to_pal` does.
fn flat(r: &ResolvedTheme, c: Rgba8) -> u32 {
    let base = r.extended_palette.window_client.with_alpha(255);
    let eff = if c.a == 255 { c } else { SrgbPremul8::from_rgba(c).over_opaque(base) };
    eff.to_colorref().raw()
}

pub(crate) fn selection_fill(r: &ResolvedTheme) -> u32 {
    r.extended_palette.accent_ramp.base.to_colorref().raw()
}

pub(crate) fn window_bg(r: &ResolvedTheme) -> u32 {
    flat(r, r.extended_palette.window_client)
}

pub(crate) fn text_primary(r: &ResolvedTheme) -> u32 {
    flat(r, r.extended_palette.text_primary)
}

pub(crate) fn text_secondary(r: &ResolvedTheme) -> u32 {
    flat(r, r.extended_palette.text_secondary)
}

pub(crate) fn control_radius_dip(r: &ResolvedTheme) -> i32 {
    r.geometry.control_radius_dip as i32
}

/// List background for a resolved theme, matching `ui::listbg` when no era override applies.
pub(crate) fn listbg_resolved(r: &ResolvedTheme) -> u32 {
    let bg = window_bg(r);
    if super::own_bg() { bg } else if r.light { winrust_common::style::card() } else { super::mix(bg, 0, 0.22) }
}

pub(crate) fn chrome_metrics(r: &ResolvedTheme, cw: i32, scale: f32) -> ExplorerEraLayout {
    let c = era_chrome(r);
    super::era::compute_era_layout(cw, c.nav, c.toolbar, c.status, r.geometry, scale)
}

/// `SolidBackgroundFillColorBaseAlt` used when Mica Alt degrades on `WA_INACTIVE` or `Tier1OpaqueGdi`.
pub(crate) const fn mica_alt_solid_fallback(light: bool) -> ColorRef {
    if light { ColorRef::from_rgb(0xDA, 0xDA, 0xDA) } else { ColorRef::from_rgb(0x0A, 0x0A, 0x0A) }
}

/// Selects `DWMSBT_TABBEDWINDOW` (Mica Alt) for Fluent 2 explorer windows on Win11 `>= 22621`,
/// degrading cleanly to `SolidBackgroundFillColorBaseAlt` (`#DADADA` / `#0A0A0A`) on `WA_INACTIVE`
/// or `Tier1OpaqueGdi`.
pub(crate) fn explorer_backdrop_action(
    r: &ResolvedTheme,
    active: bool,
    build: u32,
    tier: MaterialTier,
) -> OsBackdropAction {
    let is_mica_alt_era = r.window_chrome == ChromeKind::Modern
        && r.corners == CornerMode::Round
        && !matches!(r.era_variant, Some(EraVariant::Win10FluentDark | EraVariant::Win10FluentLight));
    if !is_mica_alt_era {
        return OsBackdropAction::Clear;
    }
    let alt_bg = mica_alt_solid_fallback(r.light);
    if !active || tier != MaterialTier::Tier2GpuHw {
        return OsBackdropAction::OpaqueFallback(alt_bg);
    }
    select_os_backdrop(build, BackdropRequest::MicaAlt, tier, false, false, alt_bg)
}

/// Body font as `(family, size_dip, weight)` for GDI painters.
pub(crate) fn body_font(r: &ResolvedTheme) -> (String, i32, i32) {
    role_font(r, TypographyRole::Body)
}

/// Caption font as `(family, size_dip, weight)` for GDI painters.
pub(crate) fn caption_font(r: &ResolvedTheme) -> (String, i32, i32) {
    role_font(r, TypographyRole::Caption)
}

fn role_font(r: &ResolvedTheme, role: TypographyRole) -> (String, i32, i32) {
    let st = r.type_scale.style_for(role, false);
    let family = style::pick_installed_family(&st, style::font_family_installed);
    (family.to_string(), st.size_dip.round() as i32, st.weight as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{resolve_with_ctx, ResolveContext, Style, UserOverrides};

    const MODERN: ExplorerEraNav = ExplorerEraNav::Modern;
    const MINIMAL: ExplorerEraToolbar = ExplorerEraToolbar::Win11Minimal;
    const WIN11_STATUS: ExplorerEraStatus = ExplorerEraStatus::Win11Minimal;

    fn resolved(style: Style, era: Option<EraVariant>) -> ResolvedTheme {
        let mut o = UserOverrides::default();
        o.era_variant = era;
        resolve_with_ctx(style, &UserOverrides::default(), &o, ResolveContext::default())
    }

    #[test]
    fn era_mapping_covers_xp_win7_win8_81_win10() {
        let cases = [
            (EraVariant::XpLunaBlue, ExplorerEraNav::XpTasksPane, ExplorerEraToolbar::XpClassicBar, ExplorerEraStatus::XpSunken, EraStatusKind::XpSunken, 22),
            (EraVariant::Win7AeroGlass, ExplorerEraNav::Win7AeroNav, ExplorerEraToolbar::Win7CommandBar, ExplorerEraStatus::Win7Details, EraStatusKind::Win7Details, 26),
            (EraVariant::Win8Metro, MODERN, ExplorerEraToolbar::Win810Ribbon, ExplorerEraStatus::Win10Flat, EraStatusKind::Win10Flat, 24),
            (EraVariant::Win81Modern, MODERN, ExplorerEraToolbar::Win810Ribbon, ExplorerEraStatus::Win10Flat, EraStatusKind::Win10Flat, 24),
            (EraVariant::Win10FluentDark, MODERN, MINIMAL, ExplorerEraStatus::Win10Flat, EraStatusKind::Win10Flat, 24),
        ];
        for (era, nav, toolbar, status, kind, h) in cases {
            let r = resolved(Style::Normal, Some(era));
            let c = era_chrome(&r);
            assert_eq!((c.nav, c.toolbar, c.status), (nav, toolbar, status), "{era:?}");
            assert_eq!(status_kind(&r), kind, "{era:?}");
            assert_eq!(status_h_dip(&r), h, "{era:?}");
            let m = chrome_metrics(&r, 1200, 1.0);
            assert_eq!(m.status_h, h, "{era:?}");
            assert_eq!(m.chrome_h, super::super::CHROME_H, "{era:?} must not inflate chrome");
        }
    }

    #[test]
    fn legacy_default_keeps_modern_chrome_and_metrics() {
        let r = resolved(Style::Normal, None);
        let c = era_chrome(&r);
        assert_eq!((c.nav, c.toolbar, c.status), (MODERN, MINIMAL, WIN11_STATUS));
        assert_eq!(status_kind(&r), EraStatusKind::Win11Minimal);
        assert_eq!(status_h_dip(&r), super::super::STATUS_H);
        assert_eq!(control_radius_dip(&r), 4);
        let m = chrome_metrics(&r, 1200, 1.0);
        assert_eq!(m.chrome_h, super::super::CHROME_H);
        assert_eq!(m.status_h, super::super::STATUS_H);
        assert_eq!(m.control_radius_px, 4);
        assert_eq!(m.xp_tasks_w, 0);
        assert_eq!(m.win7_cmd_w, 0);
    }

    #[test]
    fn extended_palette_axis_feeds_painters() {
        let legacy = resolved(Style::Normal, None);
        assert_eq!(selection_fill(&legacy), legacy.pal.accent);
        assert_eq!(window_bg(&legacy), legacy.pal.bg);
        assert_eq!(text_primary(&legacy), legacy.pal.text);
        assert_eq!(text_secondary(&legacy), legacy.pal.dim);
        let bg = window_bg(&legacy);
        let want = if super::super::own_bg() { bg } else if legacy.light { winrust_common::style::card() } else { super::super::mix(bg, 0, 0.22) };
        assert_eq!(listbg_resolved(&legacy), want);
        // An era override changes the extended palette the painters read.
        let xp = resolved(Style::Normal, Some(EraVariant::XpLunaBlue));
        assert_ne!(selection_fill(&xp), selection_fill(&legacy));
        assert_ne!(window_bg(&xp), window_bg(&legacy));
        assert_ne!(text_primary(&xp), text_primary(&legacy));
    }

    #[test]
    fn geometry_axis_controls_radius_and_layout() {
        let xp = resolved(Style::Win7, Some(EraVariant::XpLunaBlue));
        let w7 = resolved(Style::Win7, Some(EraVariant::Win7AeroGlass));
        let w10 = resolved(Style::Win7, Some(EraVariant::Win10FluentDark));
        assert_eq!(control_radius_dip(&xp), 1);
        assert_eq!(control_radius_dip(&w7), 3);
        assert_eq!(control_radius_dip(&w10), 0);
        let mp = chrome_metrics(&xp, 1000, 1.0);
        let m7 = chrome_metrics(&w7, 1000, 1.0);
        let m10 = chrome_metrics(&w10, 1000, 1.0);
        assert_eq!(mp.control_radius_px, 1);
        assert_eq!(m7.control_radius_px, 3);
        assert_eq!(m10.control_radius_px, 0);
        assert_eq!(mp.xp_tasks_w, super::super::era::XP_NAV_BAR_W);
        assert_eq!(m7.xp_tasks_w, 0);
        assert_eq!(m7.win7_cmd_w, super::super::era::win7_command_bar_h(1000));
        // DPI scale feeds the layout geometry.
        assert_eq!(chrome_metrics(&xp, 1000, 2.0).control_radius_px, 2);
    }

    #[test]
    fn typography_axis_feeds_body_and_caption_fonts() {
        let r = resolved(Style::Normal, None);
        let body = r.type_scale.style_for(TypographyRole::Body, false);
        let cap = r.type_scale.style_for(TypographyRole::Caption, false);
        let (bfam, bpx, bw) = body_font(&r);
        let (cfam, cpx, cw) = caption_font(&r);
        assert!(!bfam.is_empty() && !cfam.is_empty());
        assert_eq!(bpx, body.size_dip.round() as i32);
        assert_eq!(bw, body.weight as i32);
        assert_eq!(cpx, cap.size_dip.round() as i32);
        assert_eq!(cw, cap.weight as i32);
        // XP's Tahoma scale reaches the explorer painters.
        let xp = resolved(Style::Normal, Some(EraVariant::XpLunaBlue));
        let (xfam, xpx, _) = body_font(&xp);
        assert_ne!(xfam, bfam);
        assert_ne!(xpx, bpx);
    }

    #[test]
    fn ribbon_toolbar_never_inflates_chrome_height() {
        for era in [EraVariant::Win8Metro, EraVariant::Win81Modern] {
            let r = resolved(Style::Normal, Some(era));
            assert_eq!(era_chrome(&r).toolbar, ExplorerEraToolbar::Win810Ribbon);
            let m = chrome_metrics(&r, 1000, 1.0);
            assert_eq!(m.chrome_h, super::super::CHROME_H, "{era:?}");
        }
    }

    #[test]
    fn chrome_height_consumes_era_layout_and_keeps_legacy_value() {
        super::super::set_dpi(96);
        let wide = 1200;
        let narrow = 900;
        assert_eq!(super::super::chrome_height(wide), super::super::sc(super::super::CHROME_H));
        assert_eq!(super::super::chrome_height(narrow), super::super::sc(super::super::CHROME_H + 44));
        let m = chrome_metrics(&resolve_theme(), wide, 1.0);
        assert_eq!(super::super::chrome_height(wide), m.chrome_h);
    }

    #[test]
    fn explorer_mica_alt_uses_tabbedwindow_on_22621_and_degrades_on_inactive_or_tier1() {
        use winrust_common::materials::backdrop_os::DWMSBT_TABBEDWINDOW;
        let dark = resolved(Style::Normal, Some(EraVariant::Win11FluentDark));
        let light = resolved(Style::Normal, Some(EraVariant::Win11FluentLight));
        assert_eq!(
            explorer_backdrop_action(&dark, true, 22621, MaterialTier::Tier2GpuHw),
            OsBackdropAction::DwmSystemBackdrop(DWMSBT_TABBEDWINDOW)
        );
        assert_eq!(
            explorer_backdrop_action(&dark, false, 22621, MaterialTier::Tier2GpuHw),
            OsBackdropAction::OpaqueFallback(ColorRef::from_rgb(0x0A, 0x0A, 0x0A))
        );
        assert_eq!(
            explorer_backdrop_action(&light, true, 22621, MaterialTier::Tier1OpaqueGdi),
            OsBackdropAction::OpaqueFallback(ColorRef::from_rgb(0xDA, 0xDA, 0xDA))
        );
        let xp = resolved(Style::Normal, Some(EraVariant::XpLunaBlue));
        assert_eq!(
            explorer_backdrop_action(&xp, true, 22621, MaterialTier::Tier2GpuHw),
            OsBackdropAction::Clear
        );
    }
}
