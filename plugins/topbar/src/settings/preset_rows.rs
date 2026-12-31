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
        t!("Своё", "Custom", ar: "مخصص", ja: "カスタム", pt: "Personalizado", zh: "自定义", cs: "Vlastní", es: "Personalizado", de: "Benutzerdefiniert", fr: "Personnalisé", tr: "Özel", tw: "自訂", ko: "사용자 지정", uk: "Власне", pl: "Własne")
    } else {
        t!("Из пресета", "From preset", ar: "من الإعداد المسبق", ja: "プリセットから", pt: "Do preset", zh: "跟随预设", cs: "Z předvolby", es: "Del preset", de: "Aus Vorlage", fr: "Du préréglage", tr: "Ön ayardan", tw: "跟隨預設", ko: "프리셋 기본값", uk: "З пресету", pl: "Z motywu")
    }
}

fn tools_label(v: Option<ToolsPlacement>) -> String {
    match v {
        None => status_label(false).into(),
        Some(ToolsPlacement::LeftLead) => t!("Слева", "Left", es: "Izquierda", zh: "左侧", de: "Links", fr: "À gauche", tw: "左側", uk: "Ліворуч").into(),
        Some(ToolsPlacement::RightBeforeTray) => t!("Справа", "Right", es: "Derecha", zh: "右侧", de: "Rechts", fr: "À droite", tw: "右側", uk: "Праворуч").into(),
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
        island_dashboard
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
        tf!("{} ({})", "{} ({})", es: "{} ({})", zh: "{} ({})", de: "{} ({})", fr: "{} ({})", tw: "{} ({})", uk: "{} ({})", status_label(true), count)
    } else {
        status_label(false).into()
    };
    vec![
        head(t!("Настройка пресета", "Preset overrides", es: "Personalizaciones del preset", zh: "预设覆写", de: "Vorlagen-Anpassungen", fr: "Personnalisations du préréglage", tw: "預設覆寫", uk: "Налаштування пресету")),
        choice(
            t!("Расположение инструментов", "Tools placement", es: "Posición de herramientas", zh: "工具位置", de: "Werkzeugposition", fr: "Position des outils", tw: "工具位置", uk: "Розташування інструментів"),
            &tools_opts,
            ov.tools_placement,
            |v| {
                let _ = st::try_update_overrides(|o| apply_tools_choice(o, v));
                st::broadcast();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.tools_placement.is_some())),
        choice(
            t!("Стиль меню «Пуск»", "Start menu style", es: "Estilo de Menú Inicio", zh: "开始菜单样式", de: "Startmenü-Stil", fr: "Style du menu Démarrer", tw: "開始功能表樣式", uk: "Стиль меню «Пуск»"),
            &start_opts,
            ov.start_mode,
            |v| {
                let _ = st::try_update_overrides(|o| apply_start_choice(o, v));
                st::broadcast();
                unsafe { relook(true) };
            },
        ).hint(status_label(ov.start_mode.is_some())),
        choice(
            t!("Кнопка «Пуск»", "Start button", es: "Botón Inicio", zh: "开始按钮", de: "Start-Schaltfläche", fr: "Bouton Démarrer", tw: "開始按鈕", uk: "Кнопка «Пуск»"),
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
            t!("Сохранять настройки при смене темы", "Keep customizations when switching themes", es: "Mantener personalizaciones al cambiar de tema", zh: "切换主题时保留自定义设置", de: "Anpassungen beim Themenwechsel behalten", fr: "Conserver les personnalisations au changement de thème", tw: "切換佈景主題時保留自訂設定", uk: "Зберігати налаштування при зміні теми"),
            st::keep_overrides_on_preset_switch(),
            || {
                let _ = st::try_set_keep_overrides_on_preset_switch(!st::keep_overrides_on_preset_switch());
                st::broadcast();
                unsafe { relook(false) };
            },
        ).hint(t!("Выкл. по умолчанию: смена темы применяет новый пресет целиком", "Off by default: switching themes applies the new preset cleanly", es: "Apagado por defecto: cambiar de tema aplica el nuevo preset completo", zh: "默认关闭：切换主题时会完整应用新预设", de: "Standardmäßig aus: Ein Themenwechsel übernimmt die neue Vorlage vollständig", fr: "Désactivé par défaut : changer de thème applique entièrement le nouveau préréglage", tw: "預設關閉：切換佈景主題時會完整套用新預設", uk: "Вимк. за замовчуванням: зміна теми застосовує новий пресет цілком")),
        Row::new(
            t!("Сбросить к пресету", "Reset to preset", es: "Restaurar al preset", zh: "重置为预设", de: "Auf Vorlage zurücksetzen", fr: "Rétablir le préréglage", tw: "重設為預設值", uk: "Скинути до пресету"),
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
