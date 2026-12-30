//! Pure `overrides.txt` key=value parser and serializer (UTF-8, forward-compatible).
use super::{
    AccentSource, BackdropKind, BarLayoutMode, BarSurfaceKind, CardAnchor, ChromeKind, CornerMode,
    FontSpec, IconLook, LabelCombineMode, MaterialTier, OnAccentMode, PaletteSource, SearchMode,
    Side, StartLogoKind, StartMenuKind, TaskbarAppsStyle, ToolsPlacement, UserOverrides,
    era_variants::EraVariant, rgb,
};
use std::fmt::Write as _;

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn pct_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn parse_bool(v: &str) -> Option<bool> {
    match v { "1" | "true" => Some(true), "0" | "false" => Some(false), _ => None }
}

fn parse_hex6(v: &str) -> Option<u32> {
    if v.len() != 6 { return None; }
    let n = u32::from_str_radix(v, 16).ok()?;
    Some(rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn fmt_hex6(c: u32) -> String {
    format!("{:02X}{:02X}{:02X}", c & 255, (c >> 8) & 255, (c >> 16) & 255)
}

/// The eight custom colours as one value: `RRGGBB` per slot, `-` for a slot the user left to the
/// style (in the order of `palette::COLOR_NAMES`).
fn parse_custom_colors(v: &str) -> Option<[u32; 8]> {
    let mut out = [u32::MAX; 8];
    let mut n = 0;
    for part in v.split(',') {
        let part = part.trim();
        if part == "-" {
            n += 1;
            continue;
        }
        if n >= out.len() { return None; }
        out[n] = parse_hex6(part)?;
        n += 1;
    }
    (n == out.len() && out.iter().any(|&c| c != u32::MAX)).then_some(out)
}

fn custom_colors_text(c: &[u32; 8]) -> String {
    c.iter().map(|&v| if v == u32::MAX { "-".to_string() } else { fmt_hex6(v) }).collect::<Vec<_>>().join(",")
}

fn parse_backdrop(v: &str) -> Option<BackdropKind> {
    match v {
        "none" => Some(BackdropKind::None),
        "road" => Some(BackdropKind::RoadFaceted),
        "ruby" => Some(BackdropKind::RubyGradient),
        "liquid_glass" => Some(BackdropKind::LiquidGlass),
        _ => {
            let mut parts = v.strip_prefix("glows:")?.split(',');
            let c0 = parse_hex6(parts.next()?)?;
            let c1 = parse_hex6(parts.next()?)?;
            let c2 = parse_hex6(parts.next()?)?;
            parts.next().is_none().then_some(BackdropKind::TintedGlows([c0, c1, c2]))
        }
    }
}

fn parse_font(v: &str) -> Option<FontSpec> {
    match v {
        "sans" => Some(FontSpec::SystemSans),
        "mono" => Some(FontSpec::Monospace),
        "tahoma" => Some(FontSpec::Tahoma),
        "inter" => Some(FontSpec::Inter),
        _ => pct_decode(v.strip_prefix("custom:")?)
            .filter(|s| !s.trim().is_empty())
            .map(FontSpec::Custom),
    }
}

pub(super) fn parse_side_strict(v: &str) -> Option<Side> {
    match v.trim().to_ascii_lowercase().as_str() {
        "bottom" => Some(Side::Bottom),
        "top" => Some(Side::Top),
        "left" => Some(Side::Left),
        "right" => Some(Side::Right),
        _ => None,
    }
}

/// Parses `overrides.txt` (`key=value` UTF-8 lines). Comments (`#`), blank lines, and unknown keys are ignored.
pub fn parse_overrides(text: &str) -> UserOverrides {
    let mut o = UserOverrides::default();
    for raw in text.trim_start_matches('\u{FEFF}').lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "keep_overrides_on_preset_switch" => if let Some(b) = parse_bool(v) { o.keep_overrides_on_preset_switch = b; },
            "light" => o.light = parse_bool(v).or(o.light),
            "palette_source" => o.palette_source = match v { "static" => Some(PaletteSource::Static), "adaptive" => Some(PaletteSource::Adaptive), "wallpaper" => Some(PaletteSource::WallpaperDynamic), _ => o.palette_source },
            "accent_source" => o.accent_source = match v { "preset" => Some(AccentSource::Preset), "system" => Some(AccentSource::System), "custom" => Some(AccentSource::Custom), _ => o.accent_source },
            "on_accent" => o.on_accent = match v { "auto" => Some(OnAccentMode::Auto), "white" => Some(OnAccentMode::AlwaysWhite), "bg" => Some(OnAccentMode::AlwaysBg), _ => o.on_accent },
            "card_anchor" => o.card_anchor = match v { "white" => Some(CardAnchor::PureWhite), "mix" => Some(CardAnchor::MixBgText), _ => o.card_anchor },
            "derive_shades_on_custom" => o.derive_shades_on_custom = parse_bool(v).or(o.derive_shades_on_custom),
            "custom_colors" => o.custom_colors = parse_custom_colors(v).or(o.custom_colors),
            "bar_surface" => o.bar_surface = match v { "frosted" => Some(BarSurfaceKind::Frosted), "solid" => Some(BarSurfaceKind::Solid), "win98" => Some(BarSurfaceKind::Win98Bevel), "winxp_luna" => Some(BarSurfaceKind::WinXpLuna), "win7_aero" => Some(BarSurfaceKind::Win7Aero), "win7_dark" => Some(BarSurfaceKind::Win7Dark), "liquid_glass" => Some(BarSurfaceKind::LiquidGlass), "caelestia" => Some(BarSurfaceKind::CaelestiaBar), _ => o.bar_surface },
            "window_chrome" => o.window_chrome = match v { "modern" => Some(ChromeKind::Modern), "win98" => Some(ChromeKind::Win98Bevel), "winxp_luna" => Some(ChromeKind::WinXpLuna), "win7" => Some(ChromeKind::Win7Gloss), "glass" => Some(ChromeKind::Glass), _ => o.window_chrome },
            "backdrop" => o.backdrop = parse_backdrop(v).or(o.backdrop),
            "bar_opacity" => o.bar_opacity = v.parse::<u8>().ok().map(|n| n.min(100)).or(o.bar_opacity),
            "opaque_maximized" => o.opaque_maximized = parse_bool(v).or(o.opaque_maximized),
            "flyout_shadow_in_light" => o.flyout_shadow_in_light = parse_bool(v).or(o.flyout_shadow_in_light),
            "corners" => o.corners = match v { "round" => Some(CornerMode::Round), "square" => Some(CornerMode::Square), _ => o.corners },
            "font" => o.font = parse_font(v).or(o.font),
            "icon_look" => o.icon_look = match v { "fluent" => Some(IconLook::Fluent), "terminal" => Some(IconLook::Terminal), "tiling" => Some(IconLook::Tiling), "road" => Some(IconLook::Road), "ruby" => Some(IconLook::Ruby), "classic98" => Some(IconLook::Classic98), "aero7" => Some(IconLook::Aero7), "oxid" => Some(IconLook::Oxid), _ => o.icon_look },
            "allow_app_light_dark_toggle" => o.allow_app_light_dark_toggle = parse_bool(v).or(o.allow_app_light_dark_toggle),
            "side" => o.side = parse_side_strict(v).or(o.side),
            "layout_mode" => o.layout_mode = match v { "full" => Some(BarLayoutMode::FullWidth), "dock" => Some(BarLayoutMode::FloatingDock), "mac_dock" => Some(BarLayoutMode::MacDock), "top_strip" => Some(BarLayoutMode::TopStrip), "vertical_rail" => Some(BarLayoutMode::VerticalRail), _ => o.layout_mode },
            "tools_placement" => o.tools_placement = match v { "left" => Some(ToolsPlacement::LeftLead), "right" => Some(ToolsPlacement::RightBeforeTray), "win7" => Some(ToolsPlacement::Win7Dropdown), "dock_minimal" => Some(ToolsPlacement::DockMinimal), "caelestia" => Some(ToolsPlacement::CaelestiaVertical), _ => o.tools_placement },
            "label_combine" => o.label_combine = match v { "icons" => Some(LabelCombineMode::Icons), "titles" => Some(LabelCombineMode::Titles), "combined" => Some(LabelCombineMode::Combined), _ => o.label_combine },
            "taskbar_apps_style" => o.taskbar_apps_style = match v { "icons" => Some(TaskbarAppsStyle::IconOnly), "wide_text" => Some(TaskbarAppsStyle::WideTextButtons), _ => o.taskbar_apps_style },
            "search_mode" => o.search_mode = match v { "hidden" => Some(SearchMode::Hidden), "icon" => Some(SearchMode::Icon), "pill" => Some(SearchMode::Pill), _ => o.search_mode },
            "align_left" => o.align_left = parse_bool(v).or(o.align_left),
            "start_left" => o.start_left = parse_bool(v).or(o.start_left),
            "floating" => o.floating = parse_bool(v).or(o.floating),
            "float_over_fullscreen" => o.float_over_fullscreen = parse_bool(v).or(o.float_over_fullscreen),
            "dock_reserves_space" => o.dock_reserves_space = parse_bool(v).or(o.dock_reserves_space),
            "gear_on_bar" => o.gear_on_bar = parse_bool(v).or(o.gear_on_bar),
            "show_desktop_sliver" => o.show_desktop_sliver = parse_bool(v).or(o.show_desktop_sliver),
            "start_mode" => o.start_mode = match v {
                "win11" => Some(StartMenuKind::Win11),
                "win7" | "win7-aero" | "win7_aero" => Some(StartMenuKind::Win7),
                "winxp_cascade" | "xp_cascade" | "winxp-cascade" => Some(StartMenuKind::WinXpCascade),
                "mac" => Some(StartMenuKind::Mac),
                "metro" => Some(StartMenuKind::Metro),
                "win10_hybrid" | "win10-hybrid" => Some(StartMenuKind::Win10Hybrid),
                _ => o.start_mode,
            },
            "start_logo" => o.start_logo = match v { "win11" => Some(StartLogoKind::Win11), "win8_perspective" => Some(StartLogoKind::Win8Perspective), "win7_orb" => Some(StartLogoKind::Win7Orb), "winxp_pill" => Some(StartLogoKind::WinXpPill), "win98" => Some(StartLogoKind::Win98Flag), "mac" => Some(StartLogoKind::Mac), "terminal" => Some(StartLogoKind::Terminal), "minimal" => Some(StartLogoKind::Minimal), _ => o.start_logo },
            "start_pill_show_text" => o.start_pill_show_text = parse_bool(v).or(o.start_pill_show_text),
            "start_orb_protrude" => o.start_orb_protrude = parse_bool(v).or(o.start_orb_protrude),
            "start_button_hot_corner" => o.start_button_hot_corner = parse_bool(v).or(o.start_button_hot_corner),
            "show_favorites" => o.show_favorites = parse_bool(v).or(o.show_favorites),
            "show_recent" => o.show_recent = parse_bool(v).or(o.show_recent),
            "show_links" => o.show_links = parse_bool(v).or(o.show_links),
            "show_vpn_tile" => o.show_vpn_tile = parse_bool(v).or(o.show_vpn_tile),
            "dock_shelf" => o.dock_shelf = parse_bool(v).or(o.dock_shelf),
            "desktop_frame" => o.desktop_frame = parse_bool(v).or(o.desktop_frame),
            "island_dashboard" => o.island_dashboard = parse_bool(v).or(o.island_dashboard),
            "use_native_window_frame" => o.use_native_window_frame = parse_bool(v).or(o.use_native_window_frame),
            "material_tier" => o.material_tier = match v {
                "hc" => Some(MaterialTier::Tier0HighContrast),
                "opaque" => Some(MaterialTier::Tier1OpaqueGdi),
                "gpu" => Some(MaterialTier::Tier2GpuHw),
                _ => o.material_tier,
            },
            "era_variant" => o.era_variant = EraVariant::parse(v).or(o.era_variant),
            _ => super::overrides::codec::parse_domain_key(&mut o, k, v),
        }
    }
    super::overrides::codec::normalize_domains(&mut o);
    o
}

/// Serializes `UserOverrides` to canonical `key=value` lines (excluding `custom_colors`, which lives in `colors.txt`).
pub fn serialize_overrides(o: &UserOverrides) -> String {
    let mut s = String::new();
    let kv = |s: &mut String, k: &str, v: &str| { let _ = writeln!(s, "{k}={v}"); };
    let kb = |s: &mut String, k: &str, v: Option<bool>| if let Some(b) = v { kv(s, k, if b { "1" } else { "0" }); };
    if o.keep_overrides_on_preset_switch { kv(&mut s, "keep_overrides_on_preset_switch", "1"); }
    kb(&mut s, "light", o.light);
    if let Some(v) = o.palette_source { kv(&mut s, "palette_source", match v { PaletteSource::Static => "static", PaletteSource::Adaptive => "adaptive", PaletteSource::WallpaperDynamic => "wallpaper" }); }
    if let Some(v) = o.accent_source { kv(&mut s, "accent_source", match v { AccentSource::Preset => "preset", AccentSource::System => "system", AccentSource::Custom => "custom" }); }
    if let Some(v) = o.on_accent { kv(&mut s, "on_accent", match v { OnAccentMode::Auto => "auto", OnAccentMode::AlwaysWhite => "white", OnAccentMode::AlwaysBg => "bg" }); }
    if let Some(v) = o.card_anchor { kv(&mut s, "card_anchor", match v { CardAnchor::PureWhite => "white", CardAnchor::MixBgText => "mix" }); }
    kb(&mut s, "derive_shades_on_custom", o.derive_shades_on_custom);
    if let Some(c) = &o.custom_colors {
        if c.iter().any(|&v| v != u32::MAX) { kv(&mut s, "custom_colors", &custom_colors_text(c)); }
    }
    if let Some(v) = o.bar_surface { kv(&mut s, "bar_surface", match v { BarSurfaceKind::Frosted => "frosted", BarSurfaceKind::Solid => "solid", BarSurfaceKind::Win98Bevel => "win98", BarSurfaceKind::WinXpLuna => "winxp_luna", BarSurfaceKind::Win7Aero => "win7_aero", BarSurfaceKind::Win7Dark => "win7_dark", BarSurfaceKind::LiquidGlass => "liquid_glass", BarSurfaceKind::CaelestiaBar => "caelestia" }); }
    if let Some(v) = o.window_chrome { kv(&mut s, "window_chrome", match v { ChromeKind::Modern => "modern", ChromeKind::Win98Bevel => "win98", ChromeKind::WinXpLuna => "winxp_luna", ChromeKind::Win7Gloss => "win7", ChromeKind::Glass => "glass" }); }
    if let Some(v) = o.backdrop {
        match v {
            BackdropKind::None => kv(&mut s, "backdrop", "none"),
            BackdropKind::RoadFaceted => kv(&mut s, "backdrop", "road"),
            BackdropKind::RubyGradient => kv(&mut s, "backdrop", "ruby"),
            BackdropKind::LiquidGlass => kv(&mut s, "backdrop", "liquid_glass"),
            BackdropKind::TintedGlows([a, b, c]) => kv(&mut s, "backdrop", &format!("glows:{},{},{}", fmt_hex6(a), fmt_hex6(b), fmt_hex6(c))),
        }
    }
    if let Some(v) = o.bar_opacity { kv(&mut s, "bar_opacity", &v.min(100).to_string()); }
    kb(&mut s, "opaque_maximized", o.opaque_maximized);
    kb(&mut s, "flyout_shadow_in_light", o.flyout_shadow_in_light);
    if let Some(v) = o.corners { kv(&mut s, "corners", match v { CornerMode::Round => "round", CornerMode::Square => "square" }); }
    if let Some(v) = &o.font {
        match v {
            FontSpec::SystemSans => kv(&mut s, "font", "sans"),
            FontSpec::Monospace => kv(&mut s, "font", "mono"),
            FontSpec::Tahoma => kv(&mut s, "font", "tahoma"),
            FontSpec::Inter => kv(&mut s, "font", "inter"),
            FontSpec::Custom(name) => kv(&mut s, "font", &format!("custom:{}", pct_encode(name))),
        }
    }
    if let Some(v) = o.icon_look { kv(&mut s, "icon_look", match v { IconLook::Fluent => "fluent", IconLook::Terminal => "terminal", IconLook::Tiling => "tiling", IconLook::Road => "road", IconLook::Ruby => "ruby", IconLook::Classic98 => "classic98", IconLook::Aero7 => "aero7", IconLook::Oxid => "oxid" }); }
    kb(&mut s, "allow_app_light_dark_toggle", o.allow_app_light_dark_toggle);
    if let Some(v) = o.side { kv(&mut s, "side", v.name()); }
    if let Some(v) = o.layout_mode { kv(&mut s, "layout_mode", match v { BarLayoutMode::FullWidth => "full", BarLayoutMode::FloatingDock => "dock", BarLayoutMode::MacDock => "mac_dock", BarLayoutMode::TopStrip => "top_strip", BarLayoutMode::VerticalRail => "vertical_rail" }); }
    if let Some(v) = o.tools_placement { kv(&mut s, "tools_placement", match v { ToolsPlacement::LeftLead => "left", ToolsPlacement::RightBeforeTray => "right", ToolsPlacement::Win7Dropdown => "win7", ToolsPlacement::DockMinimal => "dock_minimal", ToolsPlacement::CaelestiaVertical => "caelestia" }); }
    if let Some(v) = o.label_combine { kv(&mut s, "label_combine", match v { LabelCombineMode::Icons => "icons", LabelCombineMode::Titles => "titles", LabelCombineMode::Combined => "combined" }); }
    if let Some(v) = o.taskbar_apps_style { kv(&mut s, "taskbar_apps_style", match v { TaskbarAppsStyle::IconOnly => "icons", TaskbarAppsStyle::WideTextButtons => "wide_text" }); }
    if let Some(v) = o.search_mode { kv(&mut s, "search_mode", match v { SearchMode::Hidden => "hidden", SearchMode::Icon => "icon", SearchMode::Pill => "pill" }); }
    kb(&mut s, "align_left", o.align_left);
    kb(&mut s, "start_left", o.start_left);
    kb(&mut s, "floating", o.floating);
    kb(&mut s, "float_over_fullscreen", o.float_over_fullscreen);
    kb(&mut s, "dock_reserves_space", o.dock_reserves_space);
    kb(&mut s, "gear_on_bar", o.gear_on_bar);
    kb(&mut s, "show_desktop_sliver", o.show_desktop_sliver);
    if let Some(v) = o.start_mode {
        kv(&mut s, "start_mode", match v {
            StartMenuKind::Win11 => "win11",
            StartMenuKind::Win7 => "win7",
            StartMenuKind::WinXpCascade => "winxp_cascade",
            StartMenuKind::Mac => "mac",
            StartMenuKind::Metro => "metro",
            StartMenuKind::Win10Hybrid => "win10_hybrid",
        });
    }
    if let Some(v) = o.start_logo { kv(&mut s, "start_logo", match v { StartLogoKind::Win11 => "win11", StartLogoKind::Win8Perspective => "win8_perspective", StartLogoKind::Win7Orb => "win7_orb", StartLogoKind::WinXpPill => "winxp_pill", StartLogoKind::Win98Flag => "win98", StartLogoKind::Mac => "mac", StartLogoKind::Terminal => "terminal", StartLogoKind::Minimal => "minimal" }); }
    kb(&mut s, "start_pill_show_text", o.start_pill_show_text);
    kb(&mut s, "start_orb_protrude", o.start_orb_protrude);
    kb(&mut s, "start_button_hot_corner", o.start_button_hot_corner);
    kb(&mut s, "show_favorites", o.show_favorites);
    kb(&mut s, "show_recent", o.show_recent);
    kb(&mut s, "show_links", o.show_links);
    kb(&mut s, "show_vpn_tile", o.show_vpn_tile);
    kb(&mut s, "dock_shelf", o.dock_shelf);
    kb(&mut s, "desktop_frame", o.desktop_frame);
    kb(&mut s, "island_dashboard", o.island_dashboard);
    kb(&mut s, "use_native_window_frame", o.use_native_window_frame);
    if let Some(v) = o.material_tier {
        kv(&mut s, "material_tier", match v {
            MaterialTier::Tier0HighContrast => "hc",
            MaterialTier::Tier1OpaqueGdi => "opaque",
            MaterialTier::Tier2GpuHw => "gpu",
        });
    }
    if let Some(v) = o.era_variant { kv(&mut s, "era_variant", v.slug()); }
    super::overrides::codec::serialize_domains(o, &mut s);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_round_trip_every_field_and_ignore_unknown_keys() {
        let full = UserOverrides {
            keep_overrides_on_preset_switch: true,
            light: Some(true),
            palette_source: Some(PaletteSource::WallpaperDynamic),
            accent_source: Some(AccentSource::System),
            custom_colors: Some({
                let mut c = [u32::MAX; 8];
                c[0] = rgb(16, 32, 48);
                c[4] = rgb(250, 128, 0);
                c[7] = rgb(1, 2, 3);
                c
            }),
            on_accent: Some(OnAccentMode::AlwaysBg),
            card_anchor: Some(CardAnchor::PureWhite),
            derive_shades_on_custom: Some(false),
            bar_surface: Some(BarSurfaceKind::Win7Dark),
            window_chrome: Some(ChromeKind::Win7Gloss),
            backdrop: Some(BackdropKind::TintedGlows([rgb(1, 2, 3), rgb(10, 20, 30), rgb(255, 128, 0)])),
            bar_opacity: Some(72),
            opaque_maximized: Some(true),
            flyout_shadow_in_light: Some(false),
            corners: Some(CornerMode::Square),
            font: Some(FontSpec::Custom("JetBrains Mono; = 微软雅黑%100".into())),
            icon_look: Some(IconLook::Aero7),
            allow_app_light_dark_toggle: Some(true),
            side: Some(Side::Right),
            layout_mode: Some(BarLayoutMode::VerticalRail),
            tools_placement: Some(ToolsPlacement::CaelestiaVertical),
            label_combine: Some(LabelCombineMode::Titles),
            taskbar_apps_style: Some(TaskbarAppsStyle::WideTextButtons),
            search_mode: Some(SearchMode::Pill),
            align_left: Some(false),
            start_left: Some(true),
            floating: Some(true),
            float_over_fullscreen: Some(true),
            dock_reserves_space: Some(false),
            gear_on_bar: Some(false),
            show_desktop_sliver: Some(true),
            start_mode: Some(StartMenuKind::Metro),
            start_logo: Some(StartLogoKind::WinXpPill),
            start_pill_show_text: Some(false),
            start_orb_protrude: Some(true),
            start_button_hot_corner: Some(true),
            show_favorites: Some(false),
            show_recent: Some(false),
            show_links: Some(true),
            show_vpn_tile: Some(true),
            dock_shelf: Some(true),
            desktop_frame: Some(true),
            island_dashboard: Some(true),
            use_native_window_frame: Some(true),
            material_tier: Some(MaterialTier::Tier1OpaqueGdi),
            era_variant: Some(EraVariant::Win81Modern),
            shell: None,
            materials: None,
            explorer: None,
            a11y_media: None,
        };
        let text = serialize_overrides(&full);
        let with_noise = format!("\u{FEFF}# comment\n\nfuture_key=xyz\nbar_opacity=150\n{text}unknown=1\n");
        assert_eq!(parse_overrides(&text), full);
        assert_eq!(parse_overrides(&with_noise), full);
    }

    #[test]
    fn custom_colors_need_all_eight_slots_and_at_least_one_colour() {
        let mut c = [u32::MAX; 8];
        c[1] = rgb(1, 2, 3);
        let text = serialize_overrides(&UserOverrides { custom_colors: Some(c), ..Default::default() });
        assert_eq!(text, "custom_colors=-,010203,-,-,-,-,-,-\n");
        assert_eq!(parse_overrides(&text).custom_colors, Some(c));
        // nothing set: the key is left out, and a line of slots alone reads back as nothing
        assert_eq!(serialize_overrides(&UserOverrides { custom_colors: Some([u32::MAX; 8]), ..Default::default() }), "");
        for bad in ["custom_colors=-,-,-", "custom_colors=-,-,-,-,-,-,-,-", "custom_colors=1,2,3,4,5,6,7,8", "custom_colors=GGGGGG,-,-,-,-,-,-,-"] {
            assert_eq!(parse_overrides(bad).custom_colors, None, "{bad}");
        }
    }

    #[test]
    fn overrides_round_trip_native_frame_and_all_material_tiers() {
        for (tier, key) in [
            (MaterialTier::Tier0HighContrast, "hc"),
            (MaterialTier::Tier1OpaqueGdi, "opaque"),
            (MaterialTier::Tier2GpuHw, "gpu"),
        ] {
            for native in [false, true] {
                let o = UserOverrides {
                    use_native_window_frame: Some(native),
                    material_tier: Some(tier),
                    ..Default::default() 
                };
                let serialized = serialize_overrides(&o);
                assert!(serialized.contains(&format!("use_native_window_frame={}", u8::from(native))));
                assert!(serialized.contains(&format!("material_tier={key}")));
                assert_eq!(parse_overrides(&serialized), o);
            }
        }
        // Invalid values are ignored and defaults stay None.
        let parsed = parse_overrides("use_native_window_frame=maybe\nmaterial_tier=warp\n");
        assert_eq!(parsed.use_native_window_frame, None);
        assert_eq!(parsed.material_tier, None);
    }

    #[test]
    fn overrides_round_trip_xp_start_pill_orb_and_taskbar_apps_style() {
        for (apps, key) in [
            (TaskbarAppsStyle::IconOnly, "icons"),
            (TaskbarAppsStyle::WideTextButtons, "wide_text"),
        ] {
            for show_text in [false, true] {
                for protrude in [false, true] {
                    let o = UserOverrides {
                        start_logo: Some(StartLogoKind::WinXpPill),
                        start_pill_show_text: Some(show_text),
                        start_orb_protrude: Some(protrude),
                        taskbar_apps_style: Some(apps),
                        ..Default::default()
                    };
                    let text = serialize_overrides(&o);
                    assert!(text.contains("start_logo=winxp_pill"));
                    assert!(text.contains(&format!("start_pill_show_text={}", u8::from(show_text))));
                    assert!(text.contains(&format!("start_orb_protrude={}", u8::from(protrude))));
                    assert!(text.contains(&format!("taskbar_apps_style={key}")));
                    assert_eq!(parse_overrides(&text), o);
                }
            }
        }
        let invalid = parse_overrides("taskbar_apps_style=grid\nstart_pill_show_text=yes\nstart_orb_protrude=2\n");
        assert_eq!(invalid.taskbar_apps_style, None);
        assert_eq!(invalid.start_pill_show_text, None);
        assert_eq!(invalid.start_orb_protrude, None);

        let xp = UserOverrides {
            bar_surface: Some(BarSurfaceKind::WinXpLuna),
            window_chrome: Some(ChromeKind::WinXpLuna),
            ..Default::default()
        };
        let xp_txt = serialize_overrides(&xp);
        assert!(xp_txt.contains("bar_surface=winxp_luna"));
        assert!(xp_txt.contains("window_chrome=winxp_luna"));
        assert_eq!(parse_overrides(&xp_txt), xp);
    }

    #[test]
    fn overrides_round_trip_winxp_cascade_and_read_aliases() {
        let o = UserOverrides {
            start_mode: Some(StartMenuKind::WinXpCascade),
            ..Default::default()
        };
        let text = serialize_overrides(&o);
        assert!(text.contains("start_mode=winxp_cascade"));
        assert_eq!(parse_overrides(&text), o);

        for alias in ["xp_cascade", "winxp-cascade", "winxp_cascade"] {
            assert_eq!(
                parse_overrides(&format!("start_mode={alias}\n")).start_mode,
                Some(StartMenuKind::WinXpCascade),
                "alias={alias}"
            );
        }
        for alias in ["win7", "win7-aero", "win7_aero"] {
            assert_eq!(
                parse_overrides(&format!("start_mode={alias}\n")).start_mode,
                Some(StartMenuKind::Win7),
                "alias={alias}"
            );
        }
        let hybrid = UserOverrides { start_mode: Some(StartMenuKind::Win10Hybrid), ..Default::default() };
        let htext = serialize_overrides(&hybrid);
        assert!(htext.contains("start_mode=win10_hybrid"));
        assert_eq!(parse_overrides(&htext), hybrid);
        assert_eq!(parse_overrides("start_mode=win10-hybrid\n").start_mode, Some(StartMenuKind::Win10Hybrid));
    }
}
