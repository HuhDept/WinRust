//! Preset override rows for Bar settings: ToolsPlacement, StartMenuKind, StartLogoKind,
//! `keep_overrides_on_preset_switch`, and Reset-to-preset.
use super::*;
use i18n::style::{self as st, StartLogoKind, StartMenuKind, TaskbarAppsStyle, ToolsPlacement, UserOverrides};

pub(super) const TOOLS_CHOICES: [Option<ToolsPlacement>; 6] = [
    None,
    Some(ToolsPlacement::LeftLead),
    Some(ToolsPlacement::RightBeforeTray),
    Some(ToolsPlacement::Win7Dropdown),
    Some(ToolsPlacement::DockMinimal),
    Some(ToolsPlacement::CaelestiaVertical),
];

pub(super) const START_CHOICES: [Option<StartMenuKind>; 6] = [
    None,
    Some(StartMenuKind::Win11),
    Some(StartMenuKind::Win7),
    Some(StartMenuKind::WinXpCascade),
    Some(StartMenuKind::Mac),
    Some(StartMenuKind::Metro),
];

pub(super) const START_LOGO_CHOICES: [Option<StartLogoKind>; 9] = [
    None,
    Some(StartLogoKind::Win11),
    Some(StartLogoKind::Win8Perspective),
    Some(StartLogoKind::Win7Orb),
    Some(StartLogoKind::WinXpPill),
    Some(StartLogoKind::Win98Flag),
    Some(StartLogoKind::Mac),
    Some(StartLogoKind::Terminal),
    Some(StartLogoKind::Minimal),
];

pub(super) const START_PILL_TEXT_CHOICES: [Option<bool>; 3] = [None, Some(true), Some(false)];
pub(super) const START_HOT_CORNER_CHOICES: [Option<bool>; 3] = [None, Some(false), Some(true)];

pub(super) const TASKBAR_APPS_CHOICES: [Option<TaskbarAppsStyle>; 3] = [
    None,
    Some(TaskbarAppsStyle::IconOnly),
    Some(TaskbarAppsStyle::WideTextButtons),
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
        Some(StartMenuKind::WinXpCascade) => "WinXP".into(),
        Some(StartMenuKind::Mac) => "Mac".into(),
        Some(StartMenuKind::Metro) => "Metro".into(),
        Some(StartMenuKind::Win10Hybrid) => "Win10 Hybrid".into(),
    }
}

fn start_logo_label(v: Option<StartLogoKind>) -> String {
    match v {
        None => status_label(false).into(),
        Some(StartLogoKind::Win11) => "Windows 11".into(),
        Some(StartLogoKind::Win8Perspective) => "Windows 8 / 10".into(),
        Some(StartLogoKind::Win7Orb) => "Windows 7 Orb".into(),
        Some(StartLogoKind::WinXpPill) => "Windows XP".into(),
        Some(StartLogoKind::Win98Flag) => "Windows 98".into(),
        Some(StartLogoKind::Mac) => "Mac".into(),
        Some(StartLogoKind::Terminal) => "Terminal".into(),
        Some(StartLogoKind::Minimal) => "Minimal".into(),
    }
}

fn start_hot_corner_label(v: Option<bool>) -> String {
    match v {
        None => status_label(false).into(),
        Some(false) => t!("Всегда видна", "Always visible", es: "Siempre visible", de: "Immer sichtbar", fr: "Toujours visible", zh: "始终显示", tw: "永遠顯示", uk: "Завжди видима").into(),
        Some(true) => t!("Скрыта (горячий угол Win8)", "Hidden (Win8 hot corner)", es: "Oculto (esquina activa Win8)", de: "Ausgeblendet (Win8-Ecke)", fr: "Masqué (coin actif Win8)", zh: "隐藏（Win8 热角）", tw: "隱藏（Win8 熱角）", uk: "Прихована (гарячий кут Win8)").into(),
    }
}

fn start_pill_text_label(v: Option<bool>) -> String {
    match v {
        None => status_label(false).into(),
        Some(true) => t!("Значок и текст", "Icon & text", es: "Ícono y texto", de: "Symbol & Text", fr: "Icône et texte", zh: "图标和文字", tw: "圖示與文字", uk: "Значок і текст").into(),
        Some(false) => t!("Только значок", "Icon only", es: "Solo ícono", de: "Nur Symbol", fr: "Icône seule", zh: "仅图标", tw: "僅圖示", uk: "Лише значок").into(),
    }
}

fn taskbar_apps_label(v: Option<TaskbarAppsStyle>) -> String {
    match v {
        None => status_label(false).into(),
        Some(TaskbarAppsStyle::IconOnly) => t!("Только значки", "Icons only", es: "Solo íconos", de: "Nur Symbole", fr: "Icônes seules", zh: "仅图标", tw: "僅圖示", uk: "Лише значки").into(),
        Some(TaskbarAppsStyle::WideTextButtons) => t!("Широкие кнопки с текстом (XP)", "Wide text buttons (XP)", es: "Botones anchos con texto (XP)", de: "Breite Textschaltflächen (XP)", fr: "Boutons larges avec texte (XP)", zh: "宽文本按钮（XP）", tw: "寬文字按鈕（XP）", uk: "Широкі кнопки з текстом (XP)").into(),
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

/// Pure helper: applies a `start_pill_show_text` selector choice to `UserOverrides`.
pub(super) fn apply_start_pill_text_choice(ov: &mut UserOverrides, val: Option<bool>) {
    ov.start_pill_show_text = val;
}

/// Pure helper: applies a `start_button_hot_corner` selector choice to `UserOverrides`.
pub(super) fn apply_start_hot_corner_choice(ov: &mut UserOverrides, val: Option<bool>) {
    ov.start_button_hot_corner = val;
}

/// Pure helper: applies a `TaskbarAppsStyle` selector choice to `UserOverrides`.
pub(super) fn apply_taskbar_apps_choice(ov: &mut UserOverrides, val: Option<TaskbarAppsStyle>) {
    ov.taskbar_apps_style = val;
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
        label_combine, taskbar_apps_style, search_mode, align_left, start_left, floating, float_over_fullscreen,
        dock_reserves_space, gear_on_bar, show_desktop_sliver, start_mode, start_logo,
        start_pill_show_text, start_orb_protrude, start_button_hot_corner,
        show_favorites, show_recent, show_links, show_vpn_tile, dock_shelf, desktop_frame,
        island_dashboard, use_native_window_frame, material_tier, era_variant
    );
    if let Some(sh) = &ov.shell {
        n += usize::from(sh.live_tiles_anim.is_some())
            + usize::from(sh.charms_bar_enabled.is_some())
            + usize::from(sh.hot_corners_enabled.is_some())
            + usize::from(sh.quick_panel_kind.is_some())
            + usize::from(sh.aero_peek_enabled.is_some())
            + usize::from(sh.flip3d_enabled.is_some())
            + usize::from(sh.flip3d_backend.is_some());
    }
    if let Some(m) = &ov.materials {
        n += usize::from(m.aero_reflection_parallax.is_some())
            + usize::from(m.texture_pack_id.is_some())
            + usize::from(m.reveal_highlight.is_some())
            + usize::from(m.internal_shadows.is_some());
    }
    if let Some(e) = &ov.explorer {
        n += usize::from(e.nav_kind.is_some())
            + usize::from(e.toolbar_kind.is_some())
            + usize::from(e.status_kind.is_some())
            + usize::from(e.taskmgr_classic_graph.is_some());
    }
    if let Some(a) = &ov.a11y_media {
        n += usize::from(a.hc_override_system.is_some())
            + usize::from(a.era_sounds_enabled.is_some())
            + usize::from(a.era_sound_pack.is_some())
            + usize::from(a.era_cursors_enabled.is_some())
            + usize::from(a.era_cursor_pack.is_some())
            + usize::from(a.era_cursors_apply_system.is_some())
            + usize::from(a.motion_instant.is_some())
            + usize::from(a.conscious_scrollbars.is_some());
    }
    if has_custom_colors && ov.custom_colors.is_none() { n += 1; }
    n
}

pub(super) unsafe fn rows() -> Vec<Row> {
    let ov = st::user_overrides();
    let tools_opts: Vec<_> = TOOLS_CHOICES.iter().map(|&v| (v, tools_label(v))).collect();
    let start_opts: Vec<_> = START_CHOICES.iter().map(|&v| (v, start_label(v))).collect();
    let start_logo_opts: Vec<_> = START_LOGO_CHOICES.iter().map(|&v| (v, start_logo_label(v))).collect();
    let start_pill_text_opts: Vec<_> = START_PILL_TEXT_CHOICES.iter().map(|&v| (v, start_pill_text_label(v))).collect();
    let start_hot_corner_opts: Vec<_> = START_HOT_CORNER_CHOICES.iter().map(|&v| (v, start_hot_corner_label(v))).collect();
    let taskbar_apps_opts: Vec<_> = TASKBAR_APPS_CHOICES.iter().map(|&v| (v, taskbar_apps_label(v))).collect();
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
                crate::set_opt(Opt::StartWin7, 0);
                crate::set_opt(Opt::StartMetro, 0);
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
        choice(
            t!("Подпись кнопки «Пуск»", "Start button label", es: "Etiqueta en botón Inicio", de: "Start-Schaltflächen-Text", fr: "Libellé du bouton Démarrer", zh: "开始按钮标签", tw: "開始按鈕標籤", uk: "Підпис кнопки «Пуск»"),
            &start_pill_text_opts,
            ov.start_pill_show_text,
            |v| {
                let _ = st::try_update_overrides(|o| apply_start_pill_text_choice(o, v));
                st::broadcast();
                second::invalidate();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.start_pill_show_text.is_some())),
        choice(
            t!("Видимость кнопки «Пуск»", "Start button visibility", es: "Visibilidad del botón Inicio", de: "Sichtbarkeit der Start-Schaltfläche", fr: "Visibilité du bouton Démarrer", zh: "开始按钮可见性", tw: "開始按鈕顯示方式", uk: "Видимість кнопки «Пуск»"),
            &start_hot_corner_opts,
            ov.start_button_hot_corner,
            |v| {
                let _ = st::try_update_overrides(|o| apply_start_hot_corner_choice(o, v));
                st::broadcast();
                second::invalidate();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.start_button_hot_corner.is_some())),
        choice(
            t!("Кнопки приложений на панели", "Taskbar app buttons", es: "Botones de apps en barra", de: "Taskleisten-App-Schaltflächen", fr: "Boutons d’applications", zh: "任务栏应用按钮", tw: "工作列應用程式按鈕", uk: "Кнопки програм на панелі"),
            &taskbar_apps_opts,
            ov.taskbar_apps_style,
            |v| {
                let _ = st::try_update_overrides(|o| apply_taskbar_apps_choice(o, v));
                st::broadcast();
                second::invalidate();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.taskbar_apps_style.is_some())),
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
                crate::set_opt(Opt::StartWin7, 0);
                crate::set_opt(Opt::StartMetro, 0);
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
        for &choice in &START_PILL_TEXT_CHOICES {
            apply_start_pill_text_choice(&mut ov, choice);
            assert_eq!(ov.start_pill_show_text, choice);
        }
        for &choice in &TASKBAR_APPS_CHOICES {
            apply_taskbar_apps_choice(&mut ov, choice);
            assert_eq!(ov.taskbar_apps_style, choice);
        }
        assert_eq!(active_override_count(&UserOverrides::default(), false), 0);
        assert_eq!(active_override_count(&UserOverrides::default(), true), 1);
        ov.tools_placement = Some(ToolsPlacement::Win7Dropdown);
        ov.start_mode = Some(StartMenuKind::Mac);
        ov.start_logo = Some(StartLogoKind::WinXpPill);
        ov.start_pill_show_text = Some(false);
        ov.taskbar_apps_style = Some(TaskbarAppsStyle::WideTextButtons);
        assert_eq!(active_override_count(&ov, false), 5);

        // Resetting overrides clears start_logo, start_pill_show_text, and taskbar_apps_style
        let reset = UserOverrides { keep_overrides_on_preset_switch: ov.keep_overrides_on_preset_switch, ..Default::default() };
        assert_eq!(reset.start_logo, None);
        assert_eq!(reset.start_pill_show_text, None);
        assert_eq!(reset.taskbar_apps_style, None);
        assert_eq!(active_override_count(&reset, false), 0);

        // Domain sub-structs are counted accurately and empty sub-structs contribute 0.
        let mut dom = UserOverrides {
            shell: Some(Default::default()),
            materials: Some(Default::default()),
            explorer: Some(Default::default()),
            a11y_media: Some(Default::default()),
            ..Default::default()
        };
        assert_eq!(active_override_count(&dom, false), 0);
        dom.shell.as_mut().unwrap().charms_bar_enabled = Some(true);
        dom.materials.as_mut().unwrap().reveal_highlight = Some(false);
        dom.explorer.as_mut().unwrap().taskmgr_classic_graph = Some(true);
        dom.a11y_media.as_mut().unwrap().motion_instant = Some(true);
        assert_eq!(active_override_count(&dom, false), 4);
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
