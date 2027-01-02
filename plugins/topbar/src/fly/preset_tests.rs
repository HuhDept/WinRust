//! Pure unit tests for flyout, Start menu, and Quick Settings decoupling via `ResolvedTheme`.

use super::*;
use i18n::style::{ALL, BarLayoutMode, BarSurfaceKind, StartMenuKind, Style, UserOverrides, resolve};

#[test]
fn show_vpn_tile_matches_main_defaults_and_is_overridable_everywhere() {
    let empty = UserOverrides::default();
    for s in ALL {
        let r = resolve(s, &empty, &empty, true);
        let expected = s != Style::Mac;
        assert_eq!(r.show_vpn_tile, expected, "preset show_vpn_tile for {s:?}");
        assert_eq!(vpn_tile_visible(true, r.show_vpn_tile), expected, "vpn visible for {s:?}");
        assert!(!vpn_tile_visible(false, r.show_vpn_tile), "no hardware hides vpn for {s:?}");
    }
    // Override unlocks VPN tile on Mac and hides it on Normal.
    let ov_on = UserOverrides { show_vpn_tile: Some(true), ..Default::default() };
    let r_mac = resolve(Style::Mac, &empty, &ov_on, true);
    assert!(vpn_tile_visible(true, r_mac.show_vpn_tile));

    let ov_off = UserOverrides { show_vpn_tile: Some(false), ..Default::default() };
    let r_norm = resolve(Style::Normal, &empty, &ov_off, true);
    assert!(!vpn_tile_visible(true, r_norm.show_vpn_tile));
}

#[test]
fn tiles_source_migrates_from_legacy_oxid_and_writes_canonical() {
    // Both exist -> canonical tiles.txt wins.
    assert_eq!(pick_tiles_source(true, true), TilesSource::Canonical);
    // Only tiles.txt exists -> canonical tiles.txt.
    assert_eq!(pick_tiles_source(true, false), TilesSource::Canonical);
    // Only tiles-oxid.txt exists -> one-time read fallback to legacy file.
    assert_eq!(pick_tiles_source(false, true), TilesSource::LegacyOxid);
    // Neither exists -> canonical tiles.txt.
    assert_eq!(pick_tiles_source(false, false), TilesSource::Canonical);
    // Save target is always canonical tiles.txt regardless of active style.
    assert_eq!(order_file().file_name().and_then(|n| n.to_str()), Some("tiles.txt"));
}

#[test]
fn fly_glass_opens_at_left_and_letters_follow_resolved_capabilities() {
    let empty = UserOverrides::default();

    // fly_glass_of reacts to LiquidGlass surface + StartMenuKind::Win7, not Style name.
    assert!(fly_glass_of(true, Kind::Quick, false));
    assert!(fly_glass_of(true, Kind::Start, false));
    assert!(!fly_glass_of(true, Kind::Start, true)); // Win7 Start stays opaque GDI even on LiquidGlass
    assert!(!fly_glass_of(false, Kind::Quick, false));

    // Normal preset with LiquidGlass bar_surface override enables glass flyouts.
    let ov_glass = UserOverrides { bar_surface: Some(BarSurfaceKind::LiquidGlass), ..Default::default() };
    let r_norm_glass = resolve(Style::Normal, &empty, &ov_glass, true);
    assert_eq!(r_norm_glass.bar_surface, BarSurfaceKind::LiquidGlass);
    assert!(fly_glass_of(r_norm_glass.bar_surface == BarSurfaceKind::LiquidGlass, Kind::Quick, false));

    // opens_at_left_for reacts to start_left, align_left, and MacDock.
    let r_norm_center = resolve(Style::Normal, &empty, &empty, true);
    assert!(!opens_at_left_for(Kind::Start, &r_norm_center));
    let r_mac = resolve(Style::Mac, &empty, &empty, true);
    assert!(opens_at_left_for(Kind::Start, &r_mac));
    assert!(!opens_at_left_for(Kind::Quick, &r_mac));
    let ov_start_left = UserOverrides { start_left: Some(true), ..Default::default() };
    let r_norm_left = resolve(Style::Normal, &empty, &ov_start_left, true);
    assert!(opens_at_left_for(Kind::Start, &r_norm_left));
    let ov_full = UserOverrides { layout_mode: Some(BarLayoutMode::FullWidth), ..Default::default() };
    let r_mac_full = resolve(Style::Mac, &empty, &ov_full, true);
    assert!(!opens_at_left_for(Kind::Start, &r_mac_full));

    // letters_enabled_for follows StartMenuKind (Win11 / Metro), not Style enum.
    assert!(letters_enabled_for(StartMenuKind::Win11));
    assert!(letters_enabled_for(StartMenuKind::Metro));
    assert!(!letters_enabled_for(StartMenuKind::Win7));
    assert!(!letters_enabled_for(StartMenuKind::WinXpCascade));
    assert!(!letters_enabled_for(StartMenuKind::Mac));
}

#[test]
fn start_favorites_links_and_recent_respect_user_overrides() {
    // Favorites: 1:1 in Mac without override, overridable via UserOverrides::show_favorites.
    assert!(fav_enabled_for(true, true, None, true));
    assert!(!fav_enabled_for(true, true, None, false));
    assert!(fav_enabled_for(true, true, Some(true), false));
    assert!(!fav_enabled_for(true, true, Some(false), true));
    assert!(!fav_enabled_for(false, true, Some(true), true));

    // Links: 1:1 in Mac without override, overridable via UserOverrides::show_links, off on non-Mac layout.
    assert!(links_enabled_for(true, true, None, 1));
    assert!(!links_enabled_for(true, true, None, 0));
    assert!(!links_enabled_for(true, true, Some(false), 1));
    assert!(links_enabled_for(true, true, Some(true), 0));
    assert!(!links_enabled_for(false, true, Some(true), 1));

    // Windows recent: explicit override beats Opt::StartRecent == Off.
    assert!(windows_recent_enabled_for(true, None, false));
    assert!(!windows_recent_enabled_for(true, None, true));
    assert!(windows_recent_enabled_for(true, Some(true), true));
    assert!(!windows_recent_enabled_for(true, Some(false), false));
}
