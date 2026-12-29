//! Built-in declarative presets for every `Style` variant.
//!
//! Each preset captures the exact default behaviour of the corresponding `Style` on `main`
//! without locking out user overrides.

use super::{
    ALL, PALS, Side, Style, rgb,
    spec::{
        BackdropKind, BarLayoutMode, BarLayoutSpec, BarSurfaceKind, CardAnchor, ChromeKind,
        ChromeSpec, CornerMode, FontSpec, IconLook, LabelCombineMode, OnAccentMode, PaletteSource,
        PaletteSpec, SearchMode, ShellExtras, StartLogoKind, StartMenuKind, StartMenuSpec,
        SurfaceSpec, ThemePreset, ToolsPlacement,
    },
};

fn base_pal(style: Style) -> super::Pal {
    let idx = ALL.iter().position(|&s| s == style).unwrap_or(0);
    PALS[idx]
}

fn default_preset(style: Style, light: bool) -> ThemePreset {
    ThemePreset {
        style,
        palette: PaletteSpec {
            base: base_pal(style),
            light,
            source: PaletteSource::Static,
            on_accent: if light { OnAccentMode::AlwaysWhite } else { OnAccentMode::Auto },
            card_anchor: if light { CardAnchor::PureWhite } else { CardAnchor::MixBgText },
            derive_shades_on_custom: true,
        },
        surface: SurfaceSpec {
            bar_surface: BarSurfaceKind::Frosted,
            window_chrome: ChromeKind::Modern,
            backdrop: BackdropKind::None,
            bar_opacity: 100,
            opaque_maximized: false,
            flyout_shadow_in_light: true,
        },
        chrome: ChromeSpec {
            corners: CornerMode::Round,
            font: FontSpec::SystemSans,
            icon_look: IconLook::Fluent,
            allow_app_light_dark_toggle: false,
        },
        bar: BarLayoutSpec {
            side: Side::Bottom,
            layout_mode: BarLayoutMode::FullWidth,
            tools_placement: ToolsPlacement::LeftLead,
            label_combine: LabelCombineMode::Combined,
            search_mode: SearchMode::Icon,
            align_left: None,
            start_left: false,
            floating: false,
            float_over_fullscreen: false,
            dock_reserves_space: true,
            gear_on_bar: true,
            show_desktop_sliver: false,
        },
        start: StartMenuSpec {
            mode: StartMenuKind::Win11,
            logo: StartLogoKind::Win11,
            show_favorites: true,
            show_recent: true,
            show_links: true,
            show_vpn_tile: true,
        },
        extras: ShellExtras {
            dock_shelf: false,
            desktop_frame: false,
            island_dashboard: false,
        },
    }
}

/// Returns the declarative default preset for any built-in `Style`.
pub fn preset_for(style: Style) -> ThemePreset {
    match style {
        Style::Normal | Style::Win11Dark => default_preset(style, false),
        Style::Win11Light => default_preset(style, true),
        Style::Terminal => {
            let mut p = default_preset(style, false);
            p.chrome.corners = CornerMode::Square;
            p.chrome.font = FontSpec::Monospace;
            p.chrome.icon_look = IconLook::Terminal;
            p.start.logo = StartLogoKind::Terminal;
            p
        }
        Style::Dock => {
            let mut p = default_preset(style, false);
            p.bar.layout_mode = BarLayoutMode::FloatingDock;
            p.bar.floating = true;
            p.bar.dock_reserves_space = false;
            p
        }
        Style::Tiling => {
            let mut p = default_preset(style, false);
            p.chrome.icon_look = IconLook::Tiling;
            p.bar.side = Side::Top;
            p.bar.layout_mode = BarLayoutMode::TopStrip;
            p
        }
        Style::Road => {
            let mut p = default_preset(style, true);
            p.surface.backdrop = BackdropKind::RoadFaceted;
            p.chrome.icon_look = IconLook::Road;
            p
        }
        Style::Ruby => {
            let mut p = default_preset(style, false);
            p.palette.on_accent = OnAccentMode::AlwaysWhite;
            p.surface.backdrop = BackdropKind::RubyGradient;
            p.chrome.icon_look = IconLook::Ruby;
            p
        }
        Style::Win98 => {
            let mut p = default_preset(style, true);
            p.surface.bar_surface = BarSurfaceKind::Win98Bevel;
            p.surface.window_chrome = ChromeKind::Win98Bevel;
            p.chrome.corners = CornerMode::Square;
            p.chrome.font = FontSpec::Tahoma;
            p.chrome.icon_look = IconLook::Classic98;
            p.start.logo = StartLogoKind::Win98Flag;
            p
        }
        Style::Win7 => {
            let mut p = default_preset(style, false);
            p.surface.bar_surface = BarSurfaceKind::Win7Aero;
            p.surface.window_chrome = ChromeKind::Win7Gloss;
            p.chrome.icon_look = IconLook::Aero7;
            p.bar.tools_placement = ToolsPlacement::Win7Dropdown;
            p.bar.label_combine = LabelCombineMode::Titles;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.bar.gear_on_bar = false;
            p.bar.show_desktop_sliver = true;
            p.start.mode = StartMenuKind::Win7;
            p.start.logo = StartLogoKind::Win7Orb;
            p
        }
        Style::Win7Dark => {
            let mut p = default_preset(style, false);
            p.surface.bar_surface = BarSurfaceKind::Win7Dark;
            p.chrome.icon_look = IconLook::Aero7;
            p.bar.tools_placement = ToolsPlacement::Win7Dropdown;
            p.bar.label_combine = LabelCombineMode::Titles;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.bar.gear_on_bar = false;
            p.bar.show_desktop_sliver = true;
            p.start.mode = StartMenuKind::Win7;
            p.start.logo = StartLogoKind::Win11;
            p
        }
        Style::Mac => {
            let mut p = default_preset(style, false);
            p.palette.source = PaletteSource::Adaptive;
            p.palette.on_accent = OnAccentMode::AlwaysWhite;
            p.surface.bar_surface = BarSurfaceKind::LiquidGlass;
            p.surface.window_chrome = ChromeKind::Glass;
            p.surface.backdrop = BackdropKind::LiquidGlass;
            p.chrome.font = FontSpec::Inter;
            p.chrome.icon_look = IconLook::Oxid;
            p.chrome.allow_app_light_dark_toggle = true;
            p.bar.layout_mode = BarLayoutMode::MacDock;
            p.bar.tools_placement = ToolsPlacement::DockMinimal;
            p.bar.search_mode = SearchMode::Pill;
            p.bar.floating = true;
            p.start.mode = StartMenuKind::Mac;
            p.start.logo = StartLogoKind::Mac;
            p.start.show_vpn_tile = false;
            p.extras.dock_shelf = true;
            p
        }
        Style::Sakura => {
            let mut p = default_preset(style, true);
            p.surface.backdrop = BackdropKind::TintedGlows([
                rgb(255, 143, 189),
                rgb(196, 156, 255),
                rgb(255, 184, 150),
            ]);
            p
        }
        Style::Lagoon => {
            let mut p = default_preset(style, false);
            p.surface.backdrop = BackdropKind::TintedGlows([
                rgb(20, 214, 190),
                rgb(36, 132, 224),
                rgb(110, 232, 170),
            ]);
            p
        }
        Style::Caelestia => {
            let mut p = default_preset(style, false);
            p.palette.source = PaletteSource::WallpaperDynamic;
            p.surface.bar_surface = BarSurfaceKind::CaelestiaBar;
            p.chrome.allow_app_light_dark_toggle = true;
            p.bar.side = Side::Left;
            p.bar.layout_mode = BarLayoutMode::VerticalRail;
            p.bar.tools_placement = ToolsPlacement::CaelestiaVertical;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.extras.desktop_frame = true;
            p.extras.island_dashboard = true;
            p
        }
        Style::WinXpClassic => {
            let mut p = default_preset(style, true);
            p.surface.bar_surface = BarSurfaceKind::Solid;
            p.surface.window_chrome = ChromeKind::Win98Bevel;
            p.chrome.corners = CornerMode::Round;
            p.chrome.font = FontSpec::Tahoma;
            p.chrome.icon_look = IconLook::Classic98;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.bar.search_mode = SearchMode::Hidden;
            p.bar.show_desktop_sliver = false;
            p.start.mode = StartMenuKind::Win7;
            p.start.logo = StartLogoKind::Win98Flag;
            p
        }
        Style::Win7Classic => {
            let mut p = default_preset(style, false);
            p.surface.bar_surface = BarSurfaceKind::Win7Aero;
            p.surface.window_chrome = ChromeKind::Win7Gloss;
            p.chrome.corners = CornerMode::Round;
            p.chrome.font = FontSpec::SystemSans;
            p.chrome.icon_look = IconLook::Aero7;
            p.bar.tools_placement = ToolsPlacement::Win7Dropdown;
            p.bar.label_combine = LabelCombineMode::Titles;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.bar.gear_on_bar = false;
            p.bar.show_desktop_sliver = true;
            p.start.mode = StartMenuKind::Win7;
            p.start.logo = StartLogoKind::Win7Orb;
            p
        }
        Style::Win8Classic => {
            let mut p = default_preset(style, true);
            p.palette.card_anchor = CardAnchor::PureWhite;
            p.palette.on_accent = OnAccentMode::AlwaysWhite;
            p.surface.bar_surface = BarSurfaceKind::Solid;
            p.surface.window_chrome = ChromeKind::Modern;
            p.chrome.corners = CornerMode::Square;
            p.chrome.font = FontSpec::SystemSans;
            p.chrome.icon_look = IconLook::Fluent;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.bar.search_mode = SearchMode::Hidden;
            p.bar.show_desktop_sliver = true;
            p.start.mode = StartMenuKind::Metro;
            p.start.logo = StartLogoKind::Win11;
            p
        }
        Style::Win81Classic => {
            let mut p = default_preset(style, true);
            p.palette.card_anchor = CardAnchor::PureWhite;
            p.palette.on_accent = OnAccentMode::AlwaysWhite;
            p.surface.bar_surface = BarSurfaceKind::Solid;
            p.surface.window_chrome = ChromeKind::Modern;
            p.chrome.corners = CornerMode::Square;
            p.chrome.font = FontSpec::SystemSans;
            p.chrome.icon_look = IconLook::Fluent;
            p.bar.tools_placement = ToolsPlacement::RightBeforeTray;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.bar.show_desktop_sliver = true;
            p.start.mode = StartMenuKind::Metro;
            p.start.logo = StartLogoKind::Win11;
            p
        }
        Style::Win10Classic => {
            let mut p = default_preset(style, false);
            p.surface.bar_surface = BarSurfaceKind::Frosted;
            p.surface.bar_opacity = 85;
            p.surface.window_chrome = ChromeKind::Modern;
            p.chrome.corners = CornerMode::Square;
            p.chrome.font = FontSpec::SystemSans;
            p.chrome.icon_look = IconLook::Fluent;
            p.bar.align_left = Some(true);
            p.bar.start_left = true;
            p.bar.search_mode = SearchMode::Pill;
            p.bar.show_desktop_sliver = true;
            p.start.mode = StartMenuKind::Win11;
            p.start.logo = StartLogoKind::Win11;
            p
        }
        Style::Win11Classic => {
            let mut p = default_preset(style, true);
            p.surface.bar_surface = BarSurfaceKind::Frosted;
            p.surface.window_chrome = ChromeKind::Modern;
            p.chrome.corners = CornerMode::Round;
            p.chrome.font = FontSpec::SystemSans;
            p.chrome.icon_look = IconLook::Fluent;
            p.bar.align_left = Some(false);
            p.bar.start_left = false;
            p.bar.search_mode = SearchMode::Pill;
            p.bar.show_desktop_sliver = true;
            p.start.mode = StartMenuKind::Win11;
            p.start.logo = StartLogoKind::Win11;
            p
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Corners, corners::square_with};

    #[test]
    fn presets_match_existing_style_behavior_1_to_1() {
        for (idx, s) in ALL.into_iter().enumerate() {
            let p = preset_for(s);
            assert_eq!(p.style, s);
            assert_eq!(p.palette.base, PALS[idx], "palette mismatch for {s:?}");
            assert_eq!(
                p.chrome.corners == CornerMode::Square,
                square_with(s, Corners::Style),
                "corners mismatch for {s:?}"
            );
            assert_eq!(p.surface.backdrop == BackdropKind::LiquidGlass, s.glass(), "glass mismatch for {s:?}");
            assert_eq!(p.start.mode == StartMenuKind::Win7, s.is_win7() || s == Style::WinXpClassic, "win7 start mismatch for {s:?}");
            assert_eq!(p.bar.tools_placement == ToolsPlacement::Win7Dropdown, s.is_win7(), "win7 tools mismatch for {s:?}");
            assert_eq!(
                p.bar.show_desktop_sliver,
                s.is_win7() || matches!(s, Style::Win8Classic | Style::Win81Classic | Style::Win10Classic | Style::Win11Classic),
                "show_desktop_sliver mismatch for {s:?}"
            );
            assert_eq!(p.bar.gear_on_bar, !s.is_win7(), "gear_on_bar mismatch for {s:?}");
            assert_eq!(p.start.show_vpn_tile, s != Style::Mac, "show_vpn_tile mismatch for {s:?}");

            // Static light styles match Style::light() directly; Adaptive/WallpaperDynamic default dark in pure preset.
            if p.palette.source == PaletteSource::Static {
                assert_eq!(
                    p.palette.light,
                    matches!(s, Style::Road | Style::Win98 | Style::Win11Light | Style::Sakura | Style::WinXpClassic | Style::Win8Classic | Style::Win81Classic | Style::Win11Classic),
                    "light mismatch for {s:?}"
                );
            }

            // Backdrops match Style::glows() / Road / Ruby / Mac.
            match s.glows() {
                Some(g) => assert_eq!(p.surface.backdrop, BackdropKind::TintedGlows(g), "glows mismatch for {s:?}"),
                None if s == Style::Road => assert_eq!(p.surface.backdrop, BackdropKind::RoadFaceted),
                None if s == Style::Ruby => assert_eq!(p.surface.backdrop, BackdropKind::RubyGradient),
                None if s == Style::Mac => assert_eq!(p.surface.backdrop, BackdropKind::LiquidGlass),
                None => assert_eq!(p.surface.backdrop, BackdropKind::None, "unexpected backdrop for {s:?}"),
            }

            // Fonts match resolve_ui_face defaults.
            let expected_font = match s {
                Style::Terminal => FontSpec::Monospace,
                Style::Win98 | Style::WinXpClassic => FontSpec::Tahoma,
                Style::Mac => FontSpec::Inter,
                _ => FontSpec::SystemSans,
            };
            assert_eq!(p.chrome.font, expected_font, "font mismatch for {s:?}");

            // Icons match style family.
            let expected_icons = match s {
                Style::Terminal => IconLook::Terminal,
                Style::Tiling => IconLook::Tiling,
                Style::Road => IconLook::Road,
                Style::Ruby => IconLook::Ruby,
                Style::Win98 | Style::WinXpClassic => IconLook::Classic98,
                Style::Win7 | Style::Win7Dark | Style::Win7Classic => IconLook::Aero7,
                Style::Mac => IconLook::Oxid,
                _ => IconLook::Fluent,
            };
            assert_eq!(p.chrome.icon_look, expected_icons, "icon_look mismatch for {s:?}");
        }
        assert_eq!(preset_for(Style::Dock).bar.tools_placement, ToolsPlacement::LeftLead);
        assert!(!preset_for(Style::Dock).bar.dock_reserves_space);
        assert_eq!(preset_for(Style::Win7Dark).surface.window_chrome, ChromeKind::Modern);
        assert_eq!(preset_for(Style::Win7Dark).surface.bar_surface, BarSurfaceKind::Win7Dark);
    }

    #[test]
    fn windows_classic_preview_presets_declare_era_defaults_and_stay_fully_overridable() {
        use crate::style::{UserOverrides, resolve};
        let empty = UserOverrides::default();

        let xp = preset_for(Style::WinXpClassic);
        assert!(xp.palette.light);
        assert_eq!(xp.surface.bar_surface, BarSurfaceKind::Solid);
        assert_eq!(xp.surface.window_chrome, ChromeKind::Win98Bevel);
        assert_eq!(xp.chrome.font, FontSpec::Tahoma);
        assert_eq!(xp.chrome.icon_look, IconLook::Classic98);
        assert_eq!(xp.bar.align_left, Some(true));
        assert!(xp.bar.start_left);
        assert_eq!(xp.bar.search_mode, SearchMode::Hidden);
        assert!(!xp.bar.show_desktop_sliver);
        assert_eq!(xp.start.mode, StartMenuKind::Win7);
        assert_eq!(xp.start.logo, StartLogoKind::Win98Flag);

        let w7 = preset_for(Style::Win7Classic);
        assert!(!w7.palette.light);
        assert_eq!(w7.surface.bar_surface, BarSurfaceKind::Win7Aero);
        assert_eq!(w7.surface.window_chrome, ChromeKind::Win7Gloss);
        assert_eq!(w7.chrome.corners, CornerMode::Round);
        assert_eq!(w7.chrome.icon_look, IconLook::Aero7);
        assert_eq!(w7.bar.tools_placement, ToolsPlacement::Win7Dropdown);
        assert_eq!(w7.bar.label_combine, LabelCombineMode::Titles);
        assert!(w7.bar.show_desktop_sliver);
        assert_eq!(w7.start.mode, StartMenuKind::Win7);
        assert_eq!(w7.start.logo, StartLogoKind::Win7Orb);

        let w8 = preset_for(Style::Win8Classic);
        assert!(w8.palette.light);
        assert_eq!(w8.palette.card_anchor, CardAnchor::PureWhite);
        assert_eq!(w8.palette.on_accent, OnAccentMode::AlwaysWhite);
        assert_eq!(w8.surface.bar_surface, BarSurfaceKind::Solid);
        assert_eq!(w8.chrome.corners, CornerMode::Square);
        assert_eq!(w8.bar.search_mode, SearchMode::Hidden);
        assert!(w8.bar.show_desktop_sliver);
        assert_eq!(w8.start.mode, StartMenuKind::Metro);
        assert_eq!(w8.start.logo, StartLogoKind::Win11);

        let w81 = preset_for(Style::Win81Classic);
        assert!(w81.palette.light);
        assert_eq!(w81.palette.card_anchor, CardAnchor::PureWhite);
        assert_eq!(w81.palette.on_accent, OnAccentMode::AlwaysWhite);
        assert_eq!(w81.palette.base.bg, rgb(112, 174, 232));
        assert_eq!(w81.palette.base.accent, rgb(24, 111, 194));
        assert_eq!(w81.surface.bar_surface, BarSurfaceKind::Solid);
        assert_eq!(w81.chrome.corners, CornerMode::Square);
        assert_eq!(w81.bar.tools_placement, ToolsPlacement::RightBeforeTray);
        assert!(w81.bar.show_desktop_sliver);
        assert_eq!(w81.start.mode, StartMenuKind::Metro);
        assert_eq!(w81.start.logo, StartLogoKind::Win11);

        let w10 = preset_for(Style::Win10Classic);
        assert!(!w10.palette.light);
        assert_eq!(w10.surface.bar_surface, BarSurfaceKind::Frosted);
        assert_eq!(w10.surface.bar_opacity, 85);
        assert_eq!(w10.chrome.corners, CornerMode::Square);
        assert_eq!(w10.bar.align_left, Some(true));
        assert!(w10.bar.start_left);
        assert_eq!(w10.bar.search_mode, SearchMode::Pill);
        assert!(w10.bar.show_desktop_sliver);
        assert_eq!(w10.start.mode, StartMenuKind::Win11);

        let w11 = preset_for(Style::Win11Classic);
        assert!(w11.palette.light);
        assert_eq!(w11.surface.bar_surface, BarSurfaceKind::Frosted);
        assert_eq!(w11.chrome.corners, CornerMode::Round);
        assert_eq!(w11.bar.align_left, Some(false));
        assert!(!w11.bar.start_left);
        assert_eq!(w11.bar.search_mode, SearchMode::Pill);
        assert!(w11.bar.show_desktop_sliver);
        assert_eq!(w11.start.mode, StartMenuKind::Win11);

        // Every classic preview preset stays 100% overridable without vetoes.
        let ov = UserOverrides {
            corners: Some(CornerMode::Round),
            search_mode: Some(SearchMode::Icon),
            start_mode: Some(StartMenuKind::Mac),
            start_logo: Some(StartLogoKind::Terminal),
            align_left: Some(false),
            show_desktop_sliver: Some(false),
            bar_opacity: Some(92),
            ..Default::default()
        };
        for s in [Style::WinXpClassic, Style::Win7Classic, Style::Win8Classic, Style::Win81Classic, Style::Win10Classic, Style::Win11Classic] {
            assert_eq!(Style::parse(s.name()), s);
            assert!(s.title().contains("(Classic)"), "title for {s:?}");
            let r = resolve(s, &empty, &ov, true);
            assert_eq!(r.corners, CornerMode::Round);
            assert_eq!(r.search_mode, SearchMode::Icon);
            assert_eq!(r.start_mode, StartMenuKind::Mac);
            assert_eq!(r.start_logo, StartLogoKind::Terminal);
            assert!(!r.align_left);
            assert!(!r.show_desktop_sliver);
            assert_eq!(r.bar_opacity, 92);
        }
    }
}
