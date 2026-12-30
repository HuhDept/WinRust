//! Preset override rows for Bar settings: ToolsPlacement, StartMenuKind, StartLogoKind,
//! `keep_overrides_on_preset_switch`, and Reset-to-preset.
use super::*;
use i18n::style::{self as st, StartLogoKind, StartMenuKind, ToolsPlacement, UserOverrides};

pub(super) const TOOLS_CHOICES: [Option<ToolsPlacement>; 6] = [
    None,
    Some(ToolsPlacement::LeftLead),
    Some(ToolsPlacement::RightBeforeTray),
    Some(ToolsPlacement::Win7Dropdown),
    Some(ToolsPlacement::DockMinimal),
    Some(ToolsPlacement::CaelestiaVertical),
];

pub(super) const START_CHOICES: [Option<StartMenuKind>; 5] = [
    None,
    Some(StartMenuKind::Win11),
    Some(StartMenuKind::Win7),
    Some(StartMenuKind::Mac),
    Some(StartMenuKind::Metro),
];

pub(super) const START_LOGO_CHOICES: [Option<StartLogoKind>; 7] = [
    None,
    Some(StartLogoKind::Win11),
    Some(StartLogoKind::Win7Orb),
    Some(StartLogoKind::Win98Flag),
    Some(StartLogoKind::Mac),
    Some(StartLogoKind::Terminal),
    Some(StartLogoKind::Minimal),
];

pub(super) fn status_label(overridden: bool) -> &'static str {
    if overridden {
        tr!("topbar.preset_custom")
    } else {
        tr!("topbar.preset_from_preset")
    }
}

fn tools_label(v: Option<ToolsPlacement>) -> String {
    match v {
        None => status_label(false).into(),
        Some(ToolsPlacement::LeftLead) => tr!("topbar.preset_tools_left").into(),
        Some(ToolsPlacement::RightBeforeTray) => tr!("topbar.preset_tools_right").into(),
        Some(ToolsPlacement::Win7Dropdown) => "Win7".into(),
        Some(ToolsPlacement::DockMinimal) => "Dock".into(),
        Some(ToolsPlacement::CaelestiaVertical) => "Caelestia".into(),
    }
}

fn start_label(v: Option<StartMenuKind>) -> String {
    match v {
        None => status_label(false).into(),
        Some(StartMenuKind::Win11) => "Win11".into(),
        Some(StartMenuKind::Win7) => "Win7".into(),
        Some(StartMenuKind::Mac) => "Mac".into(),
        Some(StartMenuKind::Metro) => "Metro".into(),
    }
}

fn start_logo_label(v: Option<StartLogoKind>) -> String {
    match v {
        None => status_label(false).into(),
        Some(StartLogoKind::Win11) => "Windows 11".into(),
        Some(StartLogoKind::Win7Orb) => "Windows 7 Orb".into(),
        Some(StartLogoKind::Win98Flag) => "Windows 98".into(),
        Some(StartLogoKind::Mac) => "Mac".into(),
        Some(StartLogoKind::Terminal) => "Terminal".into(),
        Some(StartLogoKind::Minimal) => "Minimal".into(),
    }
}

/// Pure helper: applies a `ToolsPlacement` selector choice to `UserOverrides`.
pub(super) fn apply_tools_choice(ov: &mut UserOverrides, val: Option<ToolsPlacement>) {
    ov.tools_placement = val;
}

/// Pure helper: applies a `StartMenuKind` selector choice to `UserOverrides`.
pub(super) fn apply_start_choice(ov: &mut UserOverrides, val: Option<StartMenuKind>) {
    ov.start_mode = val;
}

/// Pure helper: applies a `StartLogoKind` selector choice to `UserOverrides`.
pub(super) fn apply_start_logo_choice(ov: &mut UserOverrides, val: Option<StartLogoKind>) {
    ov.start_logo = val;
}

/// Pure helper: toggles Win7 two-column Start via `UserOverrides` on any preset (including Win7/Mac).
pub(super) fn toggle_start_win7_override(ov: &mut UserOverrides, currently_win7: bool) {
    ov.start_mode = Some(if currently_win7 { StartMenuKind::Win11 } else { StartMenuKind::Win7 });
}

/// Pure helper: counts active property overrides (plus custom colors if set).
pub(super) fn active_override_count(ov: &UserOverrides, has_custom_colors: bool) -> usize {
    let mut n = 0usize;
    macro_rules! count { ($($f:ident),+) => { $(if ov.$f.is_some() { n += 1; })+ }; }
    count!(
        light, palette_source, custom_colors, on_accent, card_anchor, derive_shades_on_custom,
        bar_surface, window_chrome, backdrop, bar_opacity, opaque_maximized, flyout_shadow_in_light,
        corners, font, icon_look, allow_app_light_dark_toggle, side, layout_mode, tools_placement,
        label_combine, search_mode, align_left, start_left, floating, float_over_fullscreen,
        dock_reserves_space, gear_on_bar, show_desktop_sliver, start_mode, start_logo,
        show_favorites, show_recent, show_links, show_vpn_tile, dock_shelf, desktop_frame,
        island_dashboard, use_native_window_frame, material_tier, era_variant
    );
    if has_custom_colors && ov.custom_colors.is_none() { n += 1; }
    n
}

pub(super) unsafe fn rows() -> Vec<Row> {
    let ov = st::user_overrides();
    let tools_opts: Vec<_> = TOOLS_CHOICES.iter().map(|&v| (v, tools_label(v))).collect();
    let start_opts: Vec<_> = START_CHOICES.iter().map(|&v| (v, start_label(v))).collect();
    let start_logo_opts: Vec<_> = START_LOGO_CHOICES.iter().map(|&v| (v, start_logo_label(v))).collect();
    let count = active_override_count(&ov, st::custom_colors().is_some());
    let reset_hint = if count > 0 {
        trf!("topbar.preset_custom_count", status_label(true), count)
    } else {
        status_label(false).into()
    };
    vec![
        head(tr!("topbar.preset_overrides")),
        choice(
            tr!("topbar.preset_tools_placement"),
            &tools_opts,
            ov.tools_placement,
            |v| {
                let _ = st::try_update_overrides(|o| apply_tools_choice(o, v));
                st::broadcast();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.tools_placement.is_some())),
        choice(
            tr!("topbar.preset_start_menu_style"),
            &start_opts,
            ov.start_mode,
            |v| {
                let _ = st::try_update_overrides(|o| apply_start_choice(o, v));
                st::broadcast();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.start_mode.is_some())),
        choice(
            tr!("topbar.preset_start_button"),
            &start_logo_opts,
            ov.start_logo,
            |v| {
                let _ = st::try_update_overrides(|o| apply_start_logo_choice(o, v));
                st::broadcast();
                second::invalidate();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.start_logo.is_some())),
        toggle(
            tr!("topbar.preset_keep_customizations"),
            st::keep_overrides_on_preset_switch(),
            || {
                let _ = st::try_set_keep_overrides_on_preset_switch(!st::keep_overrides_on_preset_switch());
                st::broadcast();
                unsafe { relook(false) };
            },
        ).hint(tr!("topbar.preset_keep_customizations_hint")),
        Row::new(
            tr!("topbar.preset_reset"),
            Kind::Danger,
            |_| {
                let _ = st::try_reset_overrides_to_preset();
                st::broadcast();
                unsafe { relook(true) };
            },
        ).hint(reset_hint),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::style::{ALL, resolve};

    #[test]
    fn tools_and_start_selectors_round_trip_to_user_overrides() {
        let mut ov = UserOverrides::default();
        for &choice in &TOOLS_CHOICES {
            apply_tools_choice(&mut ov, choice);
            assert_eq!(ov.tools_placement, choice);
        }
        for &choice in &START_CHOICES {
            apply_start_choice(&mut ov, choice);
            assert_eq!(ov.start_mode, choice);
        }
        for &choice in &START_LOGO_CHOICES {
            apply_start_logo_choice(&mut ov, choice);
            assert_eq!(ov.start_logo, choice);
        }
        assert_eq!(active_override_count(&UserOverrides::default(), false), 0);
        assert_eq!(active_override_count(&UserOverrides::default(), true), 1);
        ov.tools_placement = Some(ToolsPlacement::Win7Dropdown);
        ov.start_mode = Some(StartMenuKind::Mac);
        ov.start_logo = Some(StartLogoKind::Win7Orb);
        assert_eq!(active_override_count(&ov, false), 3);

        // Resetting overrides clears start_logo along with all other property overrides
        let reset = UserOverrides { keep_overrides_on_preset_switch: ov.keep_overrides_on_preset_switch, ..Default::default() };
        assert_eq!(reset.start_logo, None);
        assert_eq!(active_override_count(&reset, false), 0);
    }

    #[test]
    fn start_logo_override_flows_into_paint_when_opt_is_follow_theme() {
        use crate::paint::{ResolvedStartLogo, resolve_start_logo};
        let empty = UserOverrides::default();
        for s in ALL {
            let mut ov = UserOverrides::default();
            apply_start_logo_choice(&mut ov, Some(StartLogoKind::Win7Orb));
            let r_orb = resolve(s, &empty, &ov, true);
            assert_eq!(r_orb.start_logo, StartLogoKind::Win7Orb);
            assert_eq!(resolve_start_logo(0, r_orb.start_logo), ResolvedStartLogo::Win7Orb, "Win7Orb on {s:?}");

            apply_start_logo_choice(&mut ov, Some(StartLogoKind::Win11));
            let r_w11 = resolve(s, &empty, &ov, true);
            assert_eq!(r_w11.start_logo, StartLogoKind::Win11);
            assert_eq!(resolve_start_logo(0, r_w11.start_logo), ResolvedStartLogo::Win11, "Win11 on {s:?}");
        }
    }

    #[test]
    fn start_win7_toggle_works_without_veto_on_all_styles() {
        let empty = UserOverrides::default();
        for s in ALL {
            let mut ov = UserOverrides::default();
            let base_win7 = resolve(s, &empty, &ov, true).start_mode == StartMenuKind::Win7;
            toggle_start_win7_override(&mut ov, base_win7);
            let after = crate::options::start_mode_for(&resolve(s, &empty, &ov, true), &ov, false);
            assert_eq!(after == StartMenuKind::Win7, !base_win7, "StartWin7 toggle must flip on {s:?}");
        }
    }

    #[test]
    fn rows_bar_exposes_floating_dock_and_unlocked_start_win7() {
        let pos = unsafe { rows_bar::position_rows() };
        assert!(pos.iter().any(|r| r.label == "Плавающая панель"), "Floating bar must be exposed");
        assert!(pos.iter().any(|r| r.label.contains("панель парит над окнами")), "FloatDock must be exposed");
        assert!(pos.iter().any(|r| r.label == "Окна не заходят под плавающий док"), "DockSpace must be exposed");

        let btns = unsafe { rows_bar::buttons_rows() };
        let w7 = btns.iter().find(|r| r.label == "Двухколоночный Пуск, как в Windows 7").expect("StartWin7 row");
        assert!(w7.hint.is_empty(), "StartWin7 must not show a style lock hint");

        let look = unsafe { rows_look::theme_rows() };
        assert!(look.iter().any(|r| r.label == "Расположение инструментов"), "ToolsPlacement row");
        let start_pos = look.iter().position(|r| r.label == "Стиль меню «Пуск»").expect("StartMenuKind row");
        let logo_pos = look.iter().position(|r| r.label == "Кнопка «Пуск»").expect("StartLogoKind row");
        assert_eq!(logo_pos, start_pos + 1, "StartLogoKind row must sit directly below StartMenuKind");
        assert!(look.iter().any(|r| r.label == "Сохранять настройки при смене темы"), "KeepOverrides row");
        assert!(look.iter().any(|r| r.label == "Сбросить к пресету"), "ResetToPreset row");
    }
}
