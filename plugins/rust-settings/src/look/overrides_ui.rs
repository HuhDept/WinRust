//! Theme preset override controls, inheritance badges, and Reset-to-preset action.
use crate::{Cmd, Op, Row, note};
use winrust_common::style::{
    self as st, BarLayoutMode, BarSurfaceKind, StartMenuKind, ToolsPlacement, UserOverrides,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PresetOverride {
    ToolsPlacement,
    StartMenu,
    BarLayout,
    BarSurface,
}
use PresetOverride::*;

const TOOLS_OPTS: [ToolsPlacement; 5] = [
    ToolsPlacement::LeftLead,
    ToolsPlacement::RightBeforeTray,
    ToolsPlacement::Win7Dropdown,
    ToolsPlacement::DockMinimal,
    ToolsPlacement::CaelestiaVertical,
];

const START_OPTS: [StartMenuKind; 4] = [
    StartMenuKind::Win11,
    StartMenuKind::Win7,
    StartMenuKind::Mac,
    StartMenuKind::Metro,
];

const LAYOUT_OPTS: [BarLayoutMode; 5] = [
    BarLayoutMode::FullWidth,
    BarLayoutMode::FloatingDock,
    BarLayoutMode::MacDock,
    BarLayoutMode::TopStrip,
    BarLayoutMode::VerticalRail,
];

const SURFACE_OPTS: [BarSurfaceKind; 7] = [
    BarSurfaceKind::Frosted,
    BarSurfaceKind::Solid,
    BarSurfaceKind::Win98Bevel,
    BarSurfaceKind::Win7Aero,
    BarSurfaceKind::Win7Dark,
    BarSurfaceKind::LiquidGlass,
    BarSurfaceKind::CaelestiaBar,
];

/// Returns the localized inheritance badge label: "Custom" when overridden, "From preset" otherwise.
pub(crate) fn override_status_label(overridden: bool) -> &'static str {
    if overridden {
        t!("Своё", "Custom", ar: "مخصص", ja: "カスタム", pt: "Personalizado", zh: "自定义", cs: "Vlastní", es: "Personalizado", de: "Benutzerdefiniert", fr: "Personnalisé", tr: "Özel", tw: "自訂", ko: "사용자 지정", uk: "Власне", pl: "Własne")
    } else {
        t!("Из пресета", "From preset", ar: "من الإعداد المسبق", ja: "プリセットから", pt: "Do preset", zh: "跟随预设", cs: "Z předvolby", es: "Del preset", de: "Aus Vorlage", fr: "Du préréglage", tr: "Ön ayardan", tw: "跟隨預設", ko: "프리셋 기본값", uk: "З пресету", pl: "Z motywu")
    }
}

/// Returns `true` when any preset property override or custom colour is active.
pub(crate) fn has_any_preset_overrides(ov: &UserOverrides, has_custom_colors: bool) -> bool {
    ov.has_property_overrides() || has_custom_colors
}

/// Pure reset transition: clears all property overrides while preserving `keep_overrides_on_preset_switch`.
#[cfg(test)]
pub(crate) fn reset_overrides_in(ov: &UserOverrides) -> UserOverrides {
    UserOverrides {
        keep_overrides_on_preset_switch: ov.keep_overrides_on_preset_switch,
        ..Default::default()
    }
}

fn from_preset_choice() -> String {
    override_status_label(false).into()
}

fn tools_name(v: ToolsPlacement) -> &'static str {
    match v {
        ToolsPlacement::LeftLead => t!("Слева", "Left", es: "Izquierda", de: "Links", fr: "À gauche", uk: "Ліворуч"),
        ToolsPlacement::RightBeforeTray => t!("Справа перед треем", "Right before tray", es: "Derecha antes del tray", de: "Rechts vor Infobereich", fr: "À droite avant la zone", uk: "Праворуч перед треєм"),
        ToolsPlacement::Win7Dropdown => t!("Меню Win7", "Win7 menu", es: "Menú Win7", de: "Win7-Menü", fr: "Menu Win7", uk: "Меню Win7"),
        ToolsPlacement::DockMinimal => t!("Минимум (Dock)", "Dock minimal", es: "Mínimo Dock", de: "Minimal (Dock)", fr: "Minimal (Dock)", uk: "Мінімум (Dock)"),
        ToolsPlacement::CaelestiaVertical => t!("Вертикально (Caelestia)", "Caelestia vertical", es: "Vertical Caelestia", de: "Vertikal (Caelestia)", fr: "Vertical (Caelestia)", uk: "Вертикально (Caelestia)"),
    }
}

fn start_name(v: StartMenuKind) -> &'static str {
    match v {
        StartMenuKind::Win11 => "Windows 11",
        StartMenuKind::Win7 => "Windows 7",
        StartMenuKind::Mac => "Mac",
        StartMenuKind::Metro => "Metro",
    }
}

fn layout_name(v: BarLayoutMode) -> &'static str {
    match v {
        BarLayoutMode::FullWidth => t!("Во всю ширину", "Full width", es: "Barra completa", de: "Volle Breite", fr: "Pleine largeur", uk: "На всю ширину"),
        BarLayoutMode::FloatingDock => t!("Плавающий док", "Floating dock", es: "Dock flotante", de: "Schwebendes Dock", fr: "Dock flottant", uk: "Плавучий док"),
        BarLayoutMode::MacDock => "Mac Dock",
        BarLayoutMode::TopStrip => t!("Верхняя полоса", "Top strip", es: "Barra superior", de: "Obere Leiste", fr: "Bande supérieure", uk: "Верхня смуга"),
        BarLayoutMode::VerticalRail => t!("Боковая панель", "Vertical rail", es: "Riel vertical", de: "Vertikale Leiste", fr: "Barre verticale", uk: "Бічна панель"),
    }
}

fn surface_name(v: BarSurfaceKind) -> &'static str {
    match v {
        BarSurfaceKind::Frosted => t!("Матовая", "Frosted", es: "Esmerilada", de: "Mattiert", fr: "Dépolie", uk: "Матова"),
        BarSurfaceKind::Solid => t!("Сплошная", "Solid", es: "Plana", de: "Einfarbig", fr: "Unie", uk: "Суцільна"),
        BarSurfaceKind::Win98Bevel => "Win98",
        BarSurfaceKind::Win7Aero => "Win7 Aero",
        BarSurfaceKind::Win7Dark => "Win7 Dark",
        BarSurfaceKind::LiquidGlass => "Liquid Glass",
        BarSurfaceKind::CaelestiaBar => "Caelestia",
    }
}

fn format_with_badge(value: &str, overridden: bool) -> String {
    format!("{value} · {}", override_status_label(overridden))
}

fn tools_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().tools_placement;
    format_with_badge(tools_name(eff), ov.tools_placement.is_some())
}

fn start_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().start_mode;
    format_with_badge(start_name(eff), ov.start_mode.is_some())
}

fn layout_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().layout_mode;
    format_with_badge(layout_name(eff), ov.layout_mode.is_some())
}

fn surface_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().bar_surface;
    format_with_badge(surface_name(eff), ov.bar_surface.is_some())
}

fn keep_overrides_switch() -> Option<bool> {
    Some(st::keep_overrides_on_preset_switch())
}

pub(crate) fn toggle_keep_overrides() {
    let next = !st::keep_overrides_on_preset_switch();
    if st::try_set_keep_overrides_on_preset_switch(next).is_err() {
        super::write_denied_note();
    } else {
        st::broadcast();
    }
}

pub(crate) fn reset_to_preset() -> bool {
    if !has_any_preset_overrides(&st::user_overrides(), st::custom_colors().is_some()) {
        note(t!("Нет изменённых параметров пресета.", "No preset overrides to reset.", es: "No hay cambios respecto al preset.", de: "Keine Vorlagen-Überschreibungen zum Zurücksetzen.", fr: "Aucune personnalisation à réinitialiser.", uk: "Немає змінених параметрів пресету.").into());
        return false;
    }
    if st::try_reset_overrides_to_preset().is_err() {
        super::write_denied_note();
        return false;
    }
    st::broadcast();
    note(t!("Параметры восстановлены к пресету.", "Restored settings to the active preset.", es: "Personalizaciones restauradas al preset.", de: "Einstellungen auf Vorlage zurückgesetzt.", fr: "Paramètres rétablis au préréglage.", uk: "Параметри відновлено до пресету.").into());
    true
}

impl PresetOverride {
    pub(crate) fn choices_for(self, ov: &UserOverrides) -> (Vec<String>, Option<usize>) {
        match self {
            ToolsPlacement => {
                let mut labels = vec![from_preset_choice()];
                labels.extend(TOOLS_OPTS.iter().map(|&v| tools_name(v).to_string()));
                let cur = ov.tools_placement.and_then(|v| TOOLS_OPTS.iter().position(|&x| x == v)).map_or(0, |i| i + 1);
                (labels, Some(cur))
            }
            StartMenu => {
                let mut labels = vec![from_preset_choice()];
                labels.extend(START_OPTS.iter().map(|&v| start_name(v).to_string()));
                let cur = ov.start_mode.and_then(|v| START_OPTS.iter().position(|&x| x == v)).map_or(0, |i| i + 1);
                (labels, Some(cur))
            }
            BarLayout => {
                let mut labels = vec![from_preset_choice()];
                labels.extend(LAYOUT_OPTS.iter().map(|&v| layout_name(v).to_string()));
                let cur = ov.layout_mode.and_then(|v| LAYOUT_OPTS.iter().position(|&x| x == v)).map_or(0, |i| i + 1);
                (labels, Some(cur))
            }
            BarSurface => {
                let mut labels = vec![from_preset_choice()];
                labels.extend(SURFACE_OPTS.iter().map(|&v| surface_name(v).to_string()));
                let cur = ov.bar_surface.and_then(|v| SURFACE_OPTS.iter().position(|&x| x == v)).map_or(0, |i| i + 1);
                (labels, Some(cur))
            }
        }
    }

    pub(crate) fn apply_to(self, ov: &mut UserOverrides, index: usize) -> bool {
        match self {
            ToolsPlacement => {
                if index == 0 { ov.tools_placement = None; return true; }
                let Some(&v) = TOOLS_OPTS.get(index - 1) else { return false };
                ov.tools_placement = Some(v);
            }
            StartMenu => {
                if index == 0 { ov.start_mode = None; return true; }
                let Some(&v) = START_OPTS.get(index - 1) else { return false };
                ov.start_mode = Some(v);
            }
            BarLayout => {
                if index == 0 { ov.layout_mode = None; return true; }
                let Some(&v) = LAYOUT_OPTS.get(index - 1) else { return false };
                ov.layout_mode = Some(v);
            }
            BarSurface => {
                if index == 0 { ov.bar_surface = None; return true; }
                let Some(&v) = SURFACE_OPTS.get(index - 1) else { return false };
                ov.bar_surface = Some(v);
            }
        }
        true
    }

    pub(crate) fn choices(self) -> (Vec<String>, Option<usize>) {
        self.choices_for(&st::user_overrides())
    }

    pub(crate) fn choose(self, index: usize) {
        let mut ok = false;
        let res = st::try_update_overrides(|o| { ok = self.apply_to(o, index); });
        if res.is_err() {
            super::write_denied_note();
        } else if ok {
            st::broadcast();
        }
    }
}

fn reset_status_label() -> &'static str {
    if has_any_preset_overrides(&st::user_overrides(), st::custom_colors().is_some()) {
        override_status_label(true)
    } else {
        t!("Без изменений", "No changes", es: "Sin cambios", de: "Keine Änderungen", fr: "Aucun changement", uk: "Без змін")
    }
}

pub(crate) fn sync_reset_row() -> bool {
    let status = reset_status_label();
    crate::APP.with_borrow_mut(|a| {
        let Some(page) = a.pages.get_mut(crate::PERSONAL_PAGE) else { return false };
        for r in &mut page.rows {
            if let Row::Item(_, val, Cmd::ResetToPreset) = r {
                if *val != status {
                    *val = status.into();
                    return true;
                }
            }
        }
        false
    })
}

pub(crate) fn rows() -> Vec<Row> {
    let reset_status = reset_status_label();
    vec![
        Row::Header(t!("Настройка пресета", "Preset overrides", es: "Personalización del preset", de: "Vorlagen-Anpassungen", fr: "Personnalisation du préréglage", uk: "Налаштування пресету").into()),
        Row::Cycle(t!("Расположение инструментов", "Tools placement", es: "Posición de herramientas", de: "Werkzeugposition", fr: "Position des outils", uk: "Розташування інструментів").into(), tools_value, Op::PresetOverride(ToolsPlacement)),
        Row::Cycle(t!("Стиль меню «Пуск»", "Start menu style", es: "Estilo de Menú Inicio", de: "Startmenü-Stil", fr: "Style du menu Démarrer", uk: "Стиль меню «Пуск»").into(), start_value, Op::PresetOverride(StartMenu)),
        Row::Cycle(t!("Режим панели задач", "Taskbar layout mode", es: "Modo de barra", de: "Taskleisten-Modus", fr: "Mode de la barre", uk: "Режим панелі завдань").into(), layout_value, Op::PresetOverride(BarLayout)),
        Row::Cycle(t!("Поверхность панели задач", "Taskbar surface", es: "Superficie de barra", de: "Taskleisten-Oberfläche", fr: "Surface de la barre", uk: "Поверхня панелі завдань").into(), surface_value, Op::PresetOverride(BarSurface)),
        Row::Hint(
            Box::new(Row::Switch(
                t!("Сохранять настройки при смене темы", "Keep customizations when switching themes", es: "Mantener personalizaciones al cambiar de tema", de: "Anpassungen beim Themenwechsel behalten", fr: "Conserver les personnalisations au changement de thème", uk: "Зберігати налаштування при зміні теми").into(),
                keep_overrides_switch,
                Op::KeepOverrides,
            )),
            t!("Выкл. по умолчанию: смена темы применяет новый пресет целиком", "Off by default: switching themes applies the new preset cleanly", es: "Apagado por defecto: cambiar de tema aplica el nuevo preset completo", de: "Standardmäßig aus: Ein Themenwechsel übernimmt die neue Vorlage vollständig", fr: "Désactivé par défaut : changer de thème applique entièrement le nouveau préréglage", uk: "Вимк. за замовчуванням: зміна теми застосовує новий пресет цілком").into(),
        ),
        Row::Item(
            t!("Сбросить к пресету", "Reset to preset", es: "Restaurar al preset", de: "Auf Vorlage zurücksetzen", fr: "Rétablir le préréglage", uk: "Скинути до пресету").into(),
            reset_status.into(),
            Cmd::ResetToPreset,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_badges_and_presence_detection() {
        assert_eq!(override_status_label(true), "Своё");
        assert_eq!(override_status_label(false), "Из пресета");
        let empty = UserOverrides::default();
        assert!(!has_any_preset_overrides(&empty, false));
        assert!(has_any_preset_overrides(&empty, true));
        let keep_only = UserOverrides { keep_overrides_on_preset_switch: true, ..Default::default() };
        assert!(!has_any_preset_overrides(&keep_only, false));
        let with_tools = UserOverrides { tools_placement: Some(ToolsPlacement::Win7Dropdown), ..Default::default() };
        assert!(has_any_preset_overrides(&with_tools, false));
    }

    #[test]
    fn reset_to_preset_clears_properties_and_keeps_switch_preference() {
        let ov = UserOverrides {
            keep_overrides_on_preset_switch: true,
            tools_placement: Some(ToolsPlacement::RightBeforeTray),
            start_mode: Some(StartMenuKind::Win7),
            layout_mode: Some(BarLayoutMode::FloatingDock),
            bar_surface: Some(BarSurfaceKind::Win7Aero),
            ..Default::default()
        };
        let reset = reset_overrides_in(&ov);
        assert!(reset.keep_overrides_on_preset_switch);
        assert!(!reset.has_property_overrides());
        assert_eq!(reset.tools_placement, None);
        assert_eq!(reset.start_mode, None);
        assert_eq!(reset.layout_mode, None);
        assert_eq!(reset.bar_surface, None);
    }

    #[test]
    fn preset_override_pickers_round_trip_all_options() {
        for setting in [ToolsPlacement, StartMenu, BarLayout, BarSurface] {
            let mut ov = UserOverrides::default();
            let (labels, cur) = setting.choices_for(&ov);
            assert_eq!(cur, Some(0));
            for i in 1..labels.len() {
                assert!(setting.apply_to(&mut ov, i));
                assert_eq!(setting.choices_for(&ov).1, Some(i));
            }
            assert!(!setting.apply_to(&mut ov, labels.len()));
            assert!(setting.apply_to(&mut ov, 0));
            assert_eq!(setting.choices_for(&ov).1, Some(0));
        }
    }
}
