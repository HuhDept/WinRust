//! Pure unit tests verifying 1:1 preset parity and override unlockability for topbar bar rules.

use super::*;
use crate::geometry::floats_for;
use crate::paint::atmosphere::opaque_maximized_active_for;
use crate::paint::{ResolvedStartLogo, resolve_start_logo};
use crate::placement::dock_floats_over;
use crate::power::{lead_keys_for, right_tool_keys_for, search_slots_for};
use i18n::style::{
    ALL, BarLayoutMode, BarSurfaceKind, LabelCombineMode, SearchMode, Side, StartLogoKind,
    StartMenuKind, Style, ToolsPlacement, UserOverrides, resolve,
};

#[test]
fn all_15_presets_without_overrides_match_legacy_bar_behavior_1_to_1() {
    let empty = UserOverrides::default();
    for s in ALL.into_iter().take(15) {
        let r = resolve(s, &empty, &empty, true);
        let is_win7 = s.is_win7();
        let is_mac = s == Style::Mac;
        let is_dock = s == Style::Dock;
        let is_caelestia = s == Style::Caelestia;

        assert_eq!(r.show_desktop_sliver, is_win7, "show_desktop_sliver {s:?}");
        assert_eq!(
            matches!(r.bar_surface, BarSurfaceKind::Win7Aero | BarSurfaceKind::Win7Dark),
            is_win7,
            "win7_bar_surface {s:?}"
        );
        assert_eq!(r.bar_surface == BarSurfaceKind::Win7Aero, s == Style::Win7, "win7_aero {s:?}");
        assert_eq!(r.bar_surface == BarSurfaceKind::LiquidGlass, is_mac, "liquid_bar {s:?}");
        assert_eq!(r.bar_surface == BarSurfaceKind::Win98Bevel, s == Style::Win98, "win98 {s:?}");
        assert_eq!(r.bar_surface == BarSurfaceKind::CaelestiaBar, is_caelestia, "caelestia {s:?}");

        let expected_dock = is_dock || is_mac;
        assert_eq!(floats_for(r.layout_mode, r.side, false, r.floating, false), expected_dock, "dock {s:?}");
        assert_eq!(r.layout_mode == BarLayoutMode::MacDock, is_mac, "mac_dock {s:?}");

        let gear = gear_on_bar_for(false, r.gear_on_bar, r.tools_placement, None, false);
        assert_eq!(gear, !is_win7 && !is_mac, "gear_on_bar {s:?}");

        let labeled = labels_of(ButtonMode::Combined, r.label_combine, false, false);
        assert_eq!(labeled, is_win7, "labels_of {s:?}");

        let logo = resolve_start_logo(0, r.start_logo);
        let expected_logo = match r.start_logo {
            StartLogoKind::Win11 => ResolvedStartLogo::Win11,
            StartLogoKind::Win8Perspective => ResolvedStartLogo::Win8Perspective,
            StartLogoKind::Win7Orb => ResolvedStartLogo::Win7Orb,
            StartLogoKind::WinXpPill => ResolvedStartLogo::WinXpPill,
            StartLogoKind::Win98Flag => ResolvedStartLogo::Win98Flag,
            StartLogoKind::Mac => ResolvedStartLogo::Mac,
            StartLogoKind::Terminal => ResolvedStartLogo::Terminal,
            StartLogoKind::Minimal => ResolvedStartLogo::Minimal,
        };
        assert_eq!(logo, expected_logo, "start_logo {s:?}");

        let expected_tools = if is_win7 {
            ToolsPlacement::Win7Dropdown
        } else if is_mac {
            ToolsPlacement::DockMinimal
        } else if is_caelestia {
            ToolsPlacement::CaelestiaVertical
        } else {
            ToolsPlacement::LeftLead
        };
        let expected_start = if is_win7 {
            StartMenuKind::Win7
        } else if is_mac {
            StartMenuKind::Mac
        } else {
            StartMenuKind::Win11
        };
        assert_eq!(start_mode_for(&r, &empty, false), expected_start, "start_mode {s:?}");
        assert_eq!(r.show_vpn_tile, !is_mac, "show_vpn_tile {s:?}");
        assert_eq!(r.tools_placement, expected_tools, "tools_placement {s:?}");
    }
}

#[test]
fn tools_placement_override_works_uniformly_across_all_presets() {
    let empty = UserOverrides::default();
    let none: &[i32] = &[];
    for s in [Style::Win7, Style::Normal, Style::Mac, Style::Win98, Style::Caelestia] {
        // LeftLead puts Search/TaskView/Trash on the left and nothing on the right
        let ov_left = UserOverrides { tools_placement: Some(ToolsPlacement::LeftLead), ..Default::default() };
        let r = resolve(s, &empty, &ov_left, true);
        assert_eq!(lead_keys_for(r.tools_placement, 1, true, true, true), &[SEARCH, TASKVIEW, TRASH], "{s:?}");
        assert_eq!(right_tool_keys_for(r.tools_placement, 1, true, true), none, "{s:?}");
        assert!(gear_on_bar_for(false, r.gear_on_bar, r.tools_placement, None, true), "gear unlocked on {s:?}");

        // RightBeforeTray empties lead_keys and moves tools right before the tray
        let ov_right = UserOverrides { tools_placement: Some(ToolsPlacement::RightBeforeTray), ..Default::default() };
        let r = resolve(s, &empty, &ov_right, true);
        assert_eq!(lead_keys_for(r.tools_placement, 1, true, true, true), none, "{s:?}");
        assert_eq!(right_tool_keys_for(r.tools_placement, 1, true, true), &[SEARCH, TASKVIEW, TRASH], "{s:?}");
        assert_eq!(right_tool_keys_for(r.tools_placement, 4, false, true), &[SEARCH, SEARCH, SEARCH, SEARCH, TRASH], "{s:?}");

        // Win7Dropdown collapses into [TOOLS] on any preset
        let ov_w7 = UserOverrides { tools_placement: Some(ToolsPlacement::Win7Dropdown), ..Default::default() };
        let r = resolve(s, &empty, &ov_w7, true);
        assert_eq!(lead_keys_for(r.tools_placement, 1, true, true, true), &[TOOLS], "{s:?}");
        assert_eq!(lead_keys_for(r.tools_placement, 1, true, true, false), none, "{s:?}");
        assert_eq!(right_tool_keys_for(r.tools_placement, 1, true, true), none, "{s:?}");
        assert!(!gear_on_bar_for(false, r.gear_on_bar, r.tools_placement, None, true), "gear moves to dropdown {s:?}");

        // DockMinimal hides both left and right tool rows
        let ov_min = UserOverrides { tools_placement: Some(ToolsPlacement::DockMinimal), ..Default::default() };
        let r = resolve(s, &empty, &ov_min, true);
        assert_eq!(lead_keys_for(r.tools_placement, 1, true, true, true), none, "{s:?}");
        assert_eq!(right_tool_keys_for(r.tools_placement, 1, true, true), none, "{s:?}");
    }
}

#[test]
fn overrides_unlock_labels_search_pill_dock_mode_and_opaque_maximized() {
    let empty = UserOverrides::default();

    // Win7 + label_combine = Icons unlocks icon-only mode even with Opt::NeverCombine == 0
    let ov_icons = UserOverrides { label_combine: Some(LabelCombineMode::Icons), ..Default::default() };
    let r_w7 = resolve(Style::Win7, &empty, &ov_icons, true);
    assert!(!labels_of(ButtonMode::Combined, r_w7.label_combine, false, false));

    // Win7 + search_mode = Pill unlocks 4-slot wide search pill on horizontal bars
    let ov_pill = UserOverrides { search_mode: Some(SearchMode::Pill), ..Default::default() };
    let r_w7_pill = resolve(Style::Win7, &empty, &ov_pill, true);
    let (shown, wide) = search_state_for(ov_pill.search_mode, false, false, false, 0, r_w7_pill.search_mode);
    assert_eq!((shown, wide), (true, true));
    assert_eq!(search_slots_for(shown, wide, false), 4);
    assert_eq!(search_slots_for(shown, wide, true), 1); // vertical bar stays 1 slot

    // Dock / Mac + layout_mode = FullWidth disables floating dock when autohide/FloatDock are off
    let ov_full = UserOverrides { layout_mode: Some(BarLayoutMode::FullWidth), ..Default::default() };
    for s in [Style::Dock, Style::Mac] {
        let r = resolve(s, &empty, &ov_full, true);
        assert!(!floats_for(r.layout_mode, Side::Bottom, false, r.floating, false), "{s:?}");
    }

    // Normal + layout_mode = FloatingDock / MacDock enables dock on bottom edge
    for lm in [BarLayoutMode::FloatingDock, BarLayoutMode::MacDock] {
        let ov = UserOverrides { layout_mode: Some(lm), ..Default::default() };
        let r = resolve(Style::Normal, &empty, &ov, true);
        assert!(floats_for(r.layout_mode, Side::Bottom, false, r.floating, false), "{lm:?}");
        assert!(!floats_for(r.layout_mode, Side::Top, false, r.floating, false), "{lm:?} top");
    }

    // opaque_maximized is no longer vetoed by any preset and respects explicit overrides
    assert!(opaque_maximized_active_for(true, false, None, 180));
    assert!(opaque_maximized_active_for(false, true, None, 180));
    assert!(!opaque_maximized_active_for(true, true, Some(false), 180));
    assert!(!opaque_maximized_active_for(true, true, Some(true), 255));

    // dock_reserves_space override works on both Dock and MacDock
    assert!(dock_floats_over(true, false, false, false, None));
    assert!(!dock_floats_over(true, false, false, true, None));
    assert!(!dock_floats_over(true, false, false, false, Some(true)));
    assert!(dock_floats_over(true, true, false, false, Some(false)));
    assert!(!dock_floats_over(true, true, true, false, Some(true)));

    // Start logo override unlocks Win7Orb on any preset when Opt::StartLogo == FollowTheme (0)
    let ov_orb = UserOverrides { start_logo: Some(StartLogoKind::Win7Orb), ..Default::default() };
    let r_norm = resolve(Style::Normal, &empty, &ov_orb, true);
    assert_eq!(resolve_start_logo(0, r_norm.start_logo), ResolvedStartLogo::Win7Orb);
}
