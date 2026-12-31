//! Pure layered theme resolution: `preset -> saved -> user`.
//!
//! No preset may veto an explicit `Some(v)` override from `saved` or `user`.

use super::{
    MAC_LIGHT, Pal, Style,
    color::{ColorRef, ExtendedPalette, SrgbPremul8, relative_luminance},
    era_variants::{EraVariant, profile_for_variant},
    palette::custom_pal,
    presets::preset_for,
    spec::{AccentSource, CardAnchor, CornerMode, OnAccentMode, PaletteSource, ResolvedTheme, UserOverrides},
    sys_ctx::{MaterialTier, SystemHighContrastPalette},
    typography::TypeScale,
};
use crate::{motion::MotionPolicy, ui_metrics::GeometrySpec};

/// Dynamic environment inputs needed to resolve adaptive/wallpaper-driven defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ResolveContext {
    pub win11_default_center: bool,
    pub adaptive_light: bool,
    pub wallpaper_light: bool,
    pub sys_hc_colors: Option<SystemHighContrastPalette>,
    pub allow_hc_override: bool,
    /// Windows accent colour (the DWM colourisation), used when `accent_source == System`.
    pub accent: Option<ColorRef>,
}

fn pick_copy<T: Copy>(preset: T, saved: Option<T>, user: Option<T>) -> T {
    user.or(saved).unwrap_or(preset)
}

fn pick_clone<T: Clone>(preset: T, saved: &Option<T>, user: &Option<T>) -> T {
    user.as_ref().or(saved.as_ref()).cloned().unwrap_or(preset)
}

fn apply_custom_colors(base: &Pal, custom: [u32; 8], derive_shades: bool) -> Pal {
    if derive_shades {
        return custom_pal(base, custom);
    }
    let get = |i: usize, d: u32| if custom[i] == u32::MAX { d } else { custom[i] };
    Pal {
        bg: get(0, base.bg),
        line: get(1, base.line),
        hover: get(2, base.hover),
        active: get(3, base.active),
        accent: get(4, base.accent),
        text: get(5, base.text),
        dim: get(6, base.dim),
    }
}

/// Resolves a `Style` preset with persisted (`saved`) and live (`user`) overrides.
///
/// Precedence: `user` > `saved` > `preset`.
pub fn resolve(
    style: Style,
    saved: &UserOverrides,
    user: &UserOverrides,
    win11_default_center: bool,
) -> ResolvedTheme {
    resolve_with_ctx(
        style,
        saved,
        user,
        ResolveContext { win11_default_center, ..ResolveContext::default() },
    )
}

/// Resolves a `Style` preset with full dynamic context (`adaptive_light`, `wallpaper_light`, and OS alignment default).
///
/// Precedence: `user` > `saved` > `preset`.
pub fn resolve_with_ctx(
    style: Style,
    saved: &UserOverrides,
    user: &UserOverrides,
    ctx: ResolveContext,
) -> ResolvedTheme {
    let preset = preset_for(style);
    let palette_source = pick_copy(preset.palette.source, saved.palette_source, user.palette_source);
    let default_light = match palette_source {
        PaletteSource::Static => preset.palette.light,
        PaletteSource::Adaptive => ctx.adaptive_light,
        PaletteSource::WallpaperDynamic => ctx.wallpaper_light,
    };
    let mut light = pick_copy(default_light, saved.light, user.light);
    let derive_shades = pick_copy(
        preset.palette.derive_shades_on_custom,
        saved.derive_shades_on_custom,
        user.derive_shades_on_custom,
    );
    let base = if style == Style::Mac && light { MAC_LIGHT } else { preset.palette.base };
    let custom = user.custom_colors.or(saved.custom_colors);
    let mut pal = match custom {
        Some(c) => apply_custom_colors(&base, c, derive_shades),
        None => base,
    };
    // Accent precedence: the custom accent (slot 4) already won above; next the Windows accent when the
    // user chose `System`; otherwise the preset accent stays. No accent ramp yet (deferred to M2).
    let accent_source = pick_copy(AccentSource::Preset, saved.accent_source, user.accent_source);
    if !custom.is_some_and(|c| c[4] != u32::MAX) && accent_source == AccentSource::System {
        if let Some(accent) = ctx.accent {
            pal.accent = accent.raw();
        }
    }
    let default_on_accent = if light != preset.palette.light {
        if light { OnAccentMode::AlwaysWhite } else { OnAccentMode::Auto }
    } else {
        preset.palette.on_accent
    };
    let default_card_anchor = if light != preset.palette.light {
        if light { CardAnchor::PureWhite } else { CardAnchor::MixBgText }
    } else {
        preset.palette.card_anchor
    };
    let bar_opacity = pick_copy(preset.surface.bar_opacity, saved.bar_opacity, user.bar_opacity).min(100);
    let align_left = user
        .align_left
        .or(saved.align_left)
        .or(preset.bar.align_left)
        .unwrap_or(!ctx.win11_default_center);

    let mut on_accent = pick_copy(default_on_accent, saved.on_accent, user.on_accent);
    let mut card_anchor = pick_copy(default_card_anchor, saved.card_anchor, user.card_anchor);
    let mut bar_surface = pick_copy(preset.surface.bar_surface, saved.bar_surface, user.bar_surface);
    let window_chrome = pick_copy(preset.surface.window_chrome, saved.window_chrome, user.window_chrome);
    let corners = pick_copy(preset.chrome.corners, saved.corners, user.corners);
    let font = pick_clone(preset.chrome.font, &saved.font, &user.font);
    let material_tier = user.material_tier.or(saved.material_tier);

    let explicit_variant = user.era_variant.or(saved.era_variant);
    let mut era_variant = explicit_variant.or_else(|| style.classic_era().map(EraVariant::default_for));
    if material_tier == Some(MaterialTier::Tier1OpaqueGdi)
        && era_variant == Some(EraVariant::Win7AeroGlass)
        && explicit_variant.is_none()
    {
        era_variant = Some(EraVariant::Win7AeroOpaque);
    }
    // Era expansion projects the taskbar surface; an explicit bar_surface override still wins.
    if let Some(variant) = era_variant.filter(|_| user.bar_surface.is_none() && saved.bar_surface.is_none()) {
        bar_surface = variant.bar_surface();
    }

    let has_custom_colors = user.custom_colors.or(saved.custom_colors).is_some();
    let (mut pal, mut extended_palette, mut type_scale, mut geometry, mut motion, mut aero_text_glow_dip) =
        match (ctx.sys_hc_colors, ctx.allow_hc_override) {
            (Some(hc), false) => {
                let ext = ExtendedPalette::from_system_high_contrast(hc);
                (
                    ext.to_pal(),
                    ext,
                    TypeScale::derive_from(&font, window_chrome, bar_surface),
                    GeometrySpec::derive_from(corners, window_chrome, bar_surface),
                    MotionPolicy::derive_from(window_chrome, bar_surface),
                    0,
                )
            }
            _ => {
                let mut p = pal;
                let mut ext = ExtendedPalette::derive_from(p, light, on_accent, card_anchor, bar_surface, window_chrome);
                let mut ts = TypeScale::derive_from(&font, window_chrome, bar_surface);
                let mut geo = GeometrySpec::derive_from(corners, window_chrome, bar_surface);
                let mut mot = MotionPolicy::derive_from(window_chrome, bar_surface);
                let mut glow = 0u16;
                if let Some(variant) = era_variant {
                    let prof = profile_for_variant(variant);
                    if !has_custom_colors {
                        ext = prof.palette;
                        if explicit_variant.is_some() {
                            p = ext.to_pal();
                            if user.light.or(saved.light).is_none() {
                                light = relative_luminance(ext.window_client.with_alpha(255)) > 0.35;
                                if user.card_anchor.or(saved.card_anchor).is_none() {
                                    card_anchor = if light { CardAnchor::PureWhite } else { CardAnchor::MixBgText };
                                }
                                if user.on_accent.or(saved.on_accent).is_none() {
                                    on_accent = if light { OnAccentMode::AlwaysWhite } else { OnAccentMode::Auto };
                                }
                            }
                        }
                    }
                    geo = prof.geometry;
                    if let Some(c) = user.corners.or(saved.corners) {
                        if c == CornerMode::Square {
                            geo.window_radius_top_dip = 0;
                            geo.window_radius_bottom_dip = 0;
                            geo.flyout_radius_dip = 0;
                            geo.control_radius_dip = 0;
                            geo.tooltip_radius_dip = 0;
                            geo.caption_cluster_radius_dip = 0;
                        } else if geo.window_radius_top_dip == 0 {
                            geo = GeometrySpec::derive_from(c, window_chrome, bar_surface);
                        }
                    }
                    ts = if user.font.as_ref().or(saved.font.as_ref()).is_some() {
                        TypeScale::derive_from(&font, window_chrome, bar_surface)
                    } else {
                        prof.type_scale
                    };
                    mot = if user.bar_surface.or(saved.bar_surface).is_some()
                        || user.window_chrome.or(saved.window_chrome).is_some()
                    {
                        MotionPolicy::derive_from(window_chrome, bar_surface)
                    } else {
                        prof.motion
                    };
                    glow = if variant == EraVariant::Win7AeroGlass { 15 } else { 0 };
                }
                if user.a11y_media.as_ref().and_then(|a| a.motion_instant)
                    .or_else(|| saved.a11y_media.as_ref().and_then(|a| a.motion_instant))
                    == Some(true)
                {
                    mot = MotionPolicy::classic_instant();
                }
                (p, ext, ts, geo, mot, glow)
            }
        };
    // Keep bindings mutable-free after initialization.
    let _ = (&mut pal, &mut extended_palette, &mut type_scale, &mut geometry, &mut motion, &mut aero_text_glow_dip);

    ResolvedTheme {
        style,
        pal,
        extended_palette,
        type_scale,
        geometry,
        motion,
        light,
        palette_source,
        on_accent,
        card_anchor,
        derive_shades_on_custom: derive_shades,
        bar_surface,
        window_chrome,
        backdrop: pick_copy(preset.surface.backdrop, saved.backdrop, user.backdrop),
        bar_opacity,
        opaque_maximized: pick_copy(preset.surface.opaque_maximized, saved.opaque_maximized, user.opaque_maximized),
        flyout_shadow_in_light: pick_copy(
            preset.surface.flyout_shadow_in_light,
            saved.flyout_shadow_in_light,
            user.flyout_shadow_in_light,
        ),
        corners,
        font,
        icon_look: pick_copy(preset.chrome.icon_look, saved.icon_look, user.icon_look),
        allow_app_light_dark_toggle: pick_copy(
            preset.chrome.allow_app_light_dark_toggle,
            saved.allow_app_light_dark_toggle,
            user.allow_app_light_dark_toggle,
        ),
        side: pick_copy(preset.bar.side, saved.side, user.side),
        layout_mode: pick_copy(preset.bar.layout_mode, saved.layout_mode, user.layout_mode),
        tools_placement: pick_copy(preset.bar.tools_placement, saved.tools_placement, user.tools_placement),
        label_combine: pick_copy(preset.bar.label_combine, saved.label_combine, user.label_combine),
        taskbar_apps_style: pick_copy(preset.bar.taskbar_apps_style, saved.taskbar_apps_style, user.taskbar_apps_style),
        search_mode: pick_copy(preset.bar.search_mode, saved.search_mode, user.search_mode),
        align_left,
        start_left: pick_copy(preset.bar.start_left, saved.start_left, user.start_left),
        floating: pick_copy(preset.bar.floating, saved.floating, user.floating),
        float_over_fullscreen: pick_copy(
            preset.bar.float_over_fullscreen,
            saved.float_over_fullscreen,
            user.float_over_fullscreen,
        ),
        dock_reserves_space: pick_copy(
            preset.bar.dock_reserves_space,
            saved.dock_reserves_space,
            user.dock_reserves_space,
        ),
        gear_on_bar: pick_copy(preset.bar.gear_on_bar, saved.gear_on_bar, user.gear_on_bar),
        show_desktop_sliver: pick_copy(
            preset.bar.show_desktop_sliver,
            saved.show_desktop_sliver,
            user.show_desktop_sliver,
        ),
        start_mode: pick_copy(preset.start.mode, saved.start_mode, user.start_mode),
        start_logo: pick_copy(preset.start.logo, saved.start_logo, user.start_logo),
        start_pill_show_text: pick_copy(preset.start.start_pill_show_text, saved.start_pill_show_text, user.start_pill_show_text),
        start_orb_protrude: pick_copy(preset.start.start_orb_protrude, saved.start_orb_protrude, user.start_orb_protrude),
        start_button_hot_corner: pick_copy(preset.start.start_button_hot_corner, saved.start_button_hot_corner, user.start_button_hot_corner),
        show_favorites: pick_copy(preset.start.show_favorites, saved.show_favorites, user.show_favorites),
        show_recent: pick_copy(preset.start.show_recent, saved.show_recent, user.show_recent),
        show_links: pick_copy(preset.start.show_links, saved.show_links, user.show_links),
        show_vpn_tile: pick_copy(preset.start.show_vpn_tile, saved.show_vpn_tile, user.show_vpn_tile),
        dock_shelf: pick_copy(preset.extras.dock_shelf, saved.dock_shelf, user.dock_shelf),
        desktop_frame: pick_copy(preset.extras.desktop_frame, saved.desktop_frame, user.desktop_frame),
        island_dashboard: pick_copy(preset.extras.island_dashboard, saved.island_dashboard, user.island_dashboard),
        use_native_window_frame: pick_copy(false, saved.use_native_window_frame, user.use_native_window_frame),
        material_tier,
        era_variant,
        aero_text_glow_dip,
    }
}

/// Projects taskbar surface tokens (`taskbar_bg`, `taskbar_fg`, `taskbar_btn_border`) into `pal`
/// whenever the taskbar surface differs from the window client surface (e.g. Win8.1 dark taskbar vs
/// sky-blue window titlebar, or WinXP Luna Blue taskbar vs white/beige windows).
pub fn project_bar_palette(mut theme: ResolvedTheme) -> ResolvedTheme {
    let ext = &theme.extended_palette;
    if ext.taskbar_bg != ext.window_client
        || ext.taskbar_fg != ext.text_primary
        || ext.taskbar_btn_border != ext.stroke_default
    {
        let bg = ext.taskbar_bg.to_colorref().raw();
        let text = ext.taskbar_fg.to_colorref().raw();
        let line = if ext.taskbar_btn_border.a < 255 {
            SrgbPremul8::from_rgba(ext.taskbar_btn_border)
                .over_opaque(ext.taskbar_bg.with_alpha(255))
                .to_colorref()
                .raw()
        } else {
            ext.taskbar_btn_border.to_colorref().raw()
        };
        theme.pal.bg = bg;
        theme.pal.text = text;
        theme.pal.line = line;
        theme.pal.hover = if theme.bar_surface == super::BarSurfaceKind::WinXpLuna {
            super::mix(bg, super::rgb(255, 255, 255), 0.22)
        } else {
            super::mix(bg, text, 0.12)
        };
        theme.pal.active = super::mix(bg, text, 0.20);
        theme.pal.dim = if theme.era_variant == Some(EraVariant::Win8Metro) {
            super::rgb(0xB8, 0xC0, 0xCC)
        } else {
            super::mix(bg, text, 0.65)
        };
        theme.light = relative_luminance(ext.taskbar_bg.with_alpha(255)) > 0.35;
    }
    theme
}

/// Computes the `UserOverrides` to persist after switching to a different preset.
///
/// Clears all overrides by default so presets apply cleanly; preserves them intact when
/// `keep_overrides_on_preset_switch` is `true`.
pub fn switch_preset_overrides(current: &UserOverrides) -> UserOverrides {
    if current.keep_overrides_on_preset_switch {
        current.clone()
    } else {
        UserOverrides::default()
    }
}

/// Returns `true` when either the live `user` layer or the persisted `saved` layer overrides a field.
pub fn is_overridden<T>(saved: &Option<T>, user: &Option<T>) -> bool {
    user.is_some() || saved.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{
        ALL, PALS, Side, rgb,
        spec::{
            BackdropKind, BarLayoutMode, BarSurfaceKind, ChromeKind, CornerMode, FontSpec,
            StartLogoKind, StartMenuKind, TaskbarAppsStyle, ToolsPlacement,
        },
    };

    #[test]
    fn universal_overridability_no_preset_can_veto_user_override() {
        let empty = UserOverrides::default();
        for s in ALL {
            for corners in [CornerMode::Round, CornerMode::Square] {
                let u = UserOverrides { corners: Some(corners), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).corners, corners, "{s:?}");
            }
            for side in [Side::Bottom, Side::Top, Side::Left, Side::Right] {
                let u = UserOverrides { side: Some(side), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).side, side, "{s:?}");
            }
            for flag in [false, true] {
                let u = UserOverrides {
                    align_left: Some(flag),
                    start_left: Some(flag),
                    opaque_maximized: Some(flag),
                    show_desktop_sliver: Some(flag),
                    allow_app_light_dark_toggle: Some(flag),
                    start_pill_show_text: Some(flag),
                    start_orb_protrude: Some(flag),
                    start_button_hot_corner: Some(flag),
                    ..Default::default()
                };
                let r = resolve(s, &empty, &u, !flag);
                assert_eq!(r.align_left, flag, "align_left {s:?}");
                assert_eq!(r.start_left, flag, "start_left {s:?}");
                assert_eq!(r.opaque_maximized, flag, "opaque_maximized {s:?}");
                assert_eq!(r.show_desktop_sliver, flag, "show_desktop_sliver {s:?}");
                assert_eq!(r.allow_app_light_dark_toggle, flag, "allow_app_light_dark_toggle {s:?}");
                assert_eq!(r.start_pill_show_text, flag, "start_pill_show_text {s:?}");
                assert_eq!(r.start_orb_protrude, flag, "start_orb_protrude {s:?}");
                assert_eq!(r.start_button_hot_corner, flag, "start_button_hot_corner {s:?}");
            }
            for logo in [
                StartLogoKind::Win11,
                StartLogoKind::Win8Perspective,
                StartLogoKind::Win7Orb,
                StartLogoKind::WinXpPill,
                StartLogoKind::Win98Flag,
                StartLogoKind::Mac,
                StartLogoKind::Terminal,
                StartLogoKind::Minimal,
            ] {
                let u = UserOverrides { start_logo: Some(logo), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).start_logo, logo, "{s:?}");
            }
            for apps in [TaskbarAppsStyle::IconOnly, TaskbarAppsStyle::WideTextButtons] {
                let u = UserOverrides { taskbar_apps_style: Some(apps), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).taskbar_apps_style, apps, "{s:?}");
            }
            for tp in [
                ToolsPlacement::LeftLead,
                ToolsPlacement::RightBeforeTray,
                ToolsPlacement::Win7Dropdown,
                ToolsPlacement::DockMinimal,
                ToolsPlacement::CaelestiaVertical,
            ] {
                let u = UserOverrides { tools_placement: Some(tp), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).tools_placement, tp, "{s:?}");
            }
            for lm in [
                BarLayoutMode::FullWidth,
                BarLayoutMode::FloatingDock,
                BarLayoutMode::MacDock,
                BarLayoutMode::TopStrip,
                BarLayoutMode::VerticalRail,
            ] {
                let u = UserOverrides { layout_mode: Some(lm), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).layout_mode, lm, "{s:?}");
            }
            for sm in [
                StartMenuKind::Win11,
                StartMenuKind::Win7,
                StartMenuKind::WinXpCascade,
                StartMenuKind::Mac,
                StartMenuKind::Metro,
            ] {
                let u = UserOverrides { start_mode: Some(sm), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).start_mode, sm, "{s:?}");
            }
            for bs in [
                BarSurfaceKind::Frosted,
                BarSurfaceKind::Solid,
                BarSurfaceKind::Win98Bevel,
                BarSurfaceKind::WinXpLuna,
                BarSurfaceKind::Win7Aero,
                BarSurfaceKind::Win7Dark,
                BarSurfaceKind::LiquidGlass,
                BarSurfaceKind::CaelestiaBar,
            ] {
                let u = UserOverrides { bar_surface: Some(bs), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).bar_surface, bs, "{s:?}");
            }
            for wc in [ChromeKind::Modern, ChromeKind::Win98Bevel, ChromeKind::WinXpLuna, ChromeKind::Win7Gloss, ChromeKind::Glass] {
                let u = UserOverrides { window_chrome: Some(wc), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).window_chrome, wc, "{s:?}");
            }
            for bd in [
                BackdropKind::None,
                BackdropKind::RoadFaceted,
                BackdropKind::RubyGradient,
                BackdropKind::TintedGlows([rgb(1, 2, 3), rgb(4, 5, 6), rgb(7, 8, 9)]),
                BackdropKind::LiquidGlass,
            ] {
                let u = UserOverrides { backdrop: Some(bd), ..Default::default() };
                assert_eq!(resolve(s, &empty, &u, true).backdrop, bd, "{s:?}");
            }
        }
    }

    #[test]
    fn layer_precedence_user_beats_saved_beats_preset() {
        let saved = UserOverrides {
            corners: Some(CornerMode::Square),
            side: Some(Side::Top),
            bar_opacity: Some(70),
            font: Some(FontSpec::Tahoma),
            ..Default::default()
        };
        let user = UserOverrides {
            corners: Some(CornerMode::Round),
            bar_opacity: Some(150), // clamped to 100
            ..Default::default()
        };
        let r = resolve(Style::Win98, &saved, &user, true);
        assert_eq!(r.corners, CornerMode::Round); // user > saved > preset(Win98=Square)
        assert_eq!(r.side, Side::Top); // saved > preset(Win98=Bottom)
        assert_eq!(r.bar_opacity, 100); // user clamped > saved(70)
        assert_eq!(r.font, FontSpec::Tahoma); // saved
        assert_eq!(r.pal, PALS[ALL.iter().position(|&s| s == Style::Win98).unwrap()]); // preset

        assert!(is_overridden(&saved.corners, &user.corners));
        assert!(is_overridden(&saved.side, &user.side));
        assert!(!is_overridden(&saved.start_mode, &user.start_mode));
    }

    #[test]
    fn switch_preset_overrides_clears_by_default_and_preserves_when_kept() {
        let custom = UserOverrides {
            keep_overrides_on_preset_switch: false,
            corners: Some(CornerMode::Square),
            side: Some(Side::Right),
            start_mode: Some(StartMenuKind::Win7),
            custom_colors: Some([rgb(16, 32, 48), u32::MAX, u32::MAX, u32::MAX, rgb(250, 128, 0), u32::MAX, u32::MAX, u32::MAX]),
            ..Default::default()
        };
        let cleared = switch_preset_overrides(&custom);
        assert_eq!(cleared, UserOverrides::default());
        assert!(!cleared.keep_overrides_on_preset_switch);
        assert_eq!(cleared.custom_colors, None);

        let kept_in = UserOverrides { keep_overrides_on_preset_switch: true, ..custom };
        let kept_out = switch_preset_overrides(&kept_in);
        assert_eq!(kept_out, kept_in);
        assert!(kept_out.keep_overrides_on_preset_switch);
        assert_eq!(kept_out.custom_colors, kept_in.custom_colors);
    }

    #[test]
    fn win11_default_center_applies_only_when_preset_and_overrides_leave_align_unset() {
        let empty = UserOverrides::default();
        assert!(!resolve(Style::Normal, &empty, &empty, true).align_left);
        assert!(resolve(Style::Normal, &empty, &empty, false).align_left);
        // Win7 defaults to left even on Win11, yet user override still wins.
        assert!(resolve(Style::Win7, &empty, &empty, true).align_left);
        let center = UserOverrides { align_left: Some(false), ..Default::default() };
        assert!(!resolve(Style::Win7, &empty, &center, true).align_left);
    }

    #[test]
    fn palette_source_and_dynamic_light_can_be_overridden_on_any_preset() {
        let empty = UserOverrides::default();
        let wall = UserOverrides { palette_source: Some(PaletteSource::WallpaperDynamic), ..Default::default() };
        let r = resolve_with_ctx(
            Style::Normal,
            &empty,
            &wall,
            ResolveContext { win11_default_center: true, wallpaper_light: true, ..ResolveContext::default() },
        );
        assert_eq!(r.palette_source, PaletteSource::WallpaperDynamic);
        assert!(r.light);
        // Explicit user light=false beats wallpaper_light=true.
        let wall_dark = UserOverrides { light: Some(false), ..wall.clone() };
        let r2 = resolve_with_ctx(
            Style::Normal,
            &empty,
            &wall_dark,
            ResolveContext { win11_default_center: true, wallpaper_light: true, ..ResolveContext::default() },
        );
        assert!(!r2.light);
        // UserOverrides::is_empty ignores keep_overrides_on_preset_switch.
        assert!(empty.is_empty());
        assert!(UserOverrides { keep_overrides_on_preset_switch: true, ..Default::default() }.is_empty());
        assert!(!wall.is_empty());

        // motion_instant collapses animated era motion to 0ms.
        let instant_ov = UserOverrides {
            a11y_media: Some(super::super::overrides::A11yMediaOverrides {
                motion_instant: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        let r_anim = resolve(Style::Win11Classic, &empty, &empty, true);
        assert!(r_anim.motion.enter.duration_ms > 0);
        let r_inst = resolve(Style::Win11Classic, &empty, &instant_ov, true);
        assert_eq!(r_inst.motion.enter.duration_ms, 0);
        assert_eq!(r_inst.motion.control_state.duration_ms, 0);
    }

    #[test]
    fn accent_precedence_is_custom_then_system_then_preset() {
        let empty = UserOverrides::default();
        let ctx = ResolveContext { win11_default_center: true, accent: Some(ColorRef::from_rgb(10, 20, 30)), ..Default::default() };
        let preset_accent = preset_for(Style::Normal).palette.base.accent;
        // Default (no accent_source, no custom colours): the preset accent, so existing users see no change.
        assert_eq!(resolve_with_ctx(Style::Normal, &empty, &empty, ctx).pal.accent, preset_accent);
        // System: the Windows accent wins over the preset accent.
        let sys = UserOverrides { accent_source: Some(AccentSource::System), ..Default::default() };
        assert_eq!(resolve_with_ctx(Style::Normal, &empty, &sys, ctx).pal.accent, rgb(10, 20, 30));
        // System without a colourisation value, or an explicit Preset choice, keeps the preset accent.
        let no_color = ResolveContext { accent: None, ..ctx };
        assert_eq!(resolve_with_ctx(Style::Normal, &empty, &sys, no_color).pal.accent, preset_accent);
        let forced = UserOverrides { accent_source: Some(AccentSource::Preset), ..Default::default() };
        assert_eq!(resolve_with_ctx(Style::Normal, &empty, &forced, ctx).pal.accent, preset_accent);
        // Custom mode with no custom colour leaves the preset accent alone.
        let custom = UserOverrides { accent_source: Some(AccentSource::Custom), ..Default::default() };
        assert_eq!(resolve_with_ctx(Style::Normal, &empty, &custom, ctx).pal.accent, preset_accent);
        // A custom accent (slot 4) beats the Windows accent even when System is asked for.
        let mut c = [u32::MAX; 8];
        c[4] = rgb(1, 2, 3);
        let painted = UserOverrides { accent_source: Some(AccentSource::System), custom_colors: Some(c), ..sys.clone() };
        assert_eq!(resolve_with_ctx(Style::Normal, &empty, &painted, ctx).pal.accent, rgb(1, 2, 3));
        // Custom colours that leave slot 4 unset still let the Windows accent through.
        let mut bg_only = [u32::MAX; 8];
        bg_only[0] = rgb(9, 9, 9);
        let bg_user = UserOverrides { accent_source: Some(AccentSource::System), custom_colors: Some(bg_only), ..Default::default() };
        assert_eq!(resolve_with_ctx(Style::Normal, &empty, &bg_user, ctx).pal.accent, rgb(10, 20, 30));
        // The saved layer is beaten by the user layer for accent_source.
        let saved_sys = UserOverrides { accent_source: Some(AccentSource::System), ..Default::default() };
        assert_eq!(resolve_with_ctx(Style::Normal, &saved_sys, &forced, ctx).pal.accent, preset_accent);
        assert_eq!(resolve_with_ctx(Style::Normal, &saved_sys, &empty, ctx).pal.accent, rgb(10, 20, 30));
    }
}
