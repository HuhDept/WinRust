//! Theme preset override controls, inheritance badges, and Reset-to-preset action.
use crate::{Cmd, Op, Row, note};
use winrust_common::style::{
    self as st, BarLayoutMode, BarSurfaceKind, StartLogoKind, StartMenuKind, TaskbarAppsStyle,
    ToolsPlacement, UserOverrides,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PresetOverride {
    ToolsPlacement,
    StartMenu,
    StartLogo,
    StartPillText,
    StartHotCorner,
    TaskbarApps,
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

const START_OPTS: [StartMenuKind; 5] = [
    StartMenuKind::Win11,
    StartMenuKind::Win7,
    StartMenuKind::WinXpCascade,
    StartMenuKind::Mac,
    StartMenuKind::Metro,
];

const START_LOGO_OPTS: [StartLogoKind; 8] = [
    StartLogoKind::Win11,
    StartLogoKind::Win8Perspective,
    StartLogoKind::Win7Orb,
    StartLogoKind::WinXpPill,
    StartLogoKind::Win98Flag,
    StartLogoKind::Mac,
    StartLogoKind::Terminal,
    StartLogoKind::Minimal,
];

const START_PILL_TEXT_OPTS: [bool; 2] = [true, false];
const START_HOT_CORNER_OPTS: [bool; 2] = [false, true];

const TASKBAR_APPS_OPTS: [TaskbarAppsStyle; 2] = [
    TaskbarAppsStyle::IconOnly,
    TaskbarAppsStyle::WideTextButtons,
];

const LAYOUT_OPTS: [BarLayoutMode; 5] = [
    BarLayoutMode::FullWidth,
    BarLayoutMode::FloatingDock,
    BarLayoutMode::MacDock,
    BarLayoutMode::TopStrip,
    BarLayoutMode::VerticalRail,
];

const SURFACE_OPTS: [BarSurfaceKind; 8] = [
    BarSurfaceKind::Frosted,
    BarSurfaceKind::Solid,
    BarSurfaceKind::Win98Bevel,
    BarSurfaceKind::WinXpLuna,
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
        ToolsPlacement::LeftLead => t!("Слева", "Left", es: "Izquierda", de: "Links", fr: "À gauche", tw: "左側", uk: "Ліворуч"),
        ToolsPlacement::RightBeforeTray => t!("Справа перед треем", "Right before tray", es: "Derecha antes del tray", de: "Rechts vor Infobereich", fr: "À droite avant la zone", tw: "系統匣左側", uk: "Праворуч перед треєм"),
        ToolsPlacement::Win7Dropdown => t!("Меню Win7", "Win7 menu", es: "Menú Win7", de: "Win7-Menü", fr: "Menu Win7", tw: "Win7 功能表", uk: "Меню Win7"),
        ToolsPlacement::DockMinimal => t!("Минимум (Dock)", "Dock minimal", es: "Mínimo Dock", de: "Minimal (Dock)", fr: "Minimal (Dock)", tw: "精簡 Dock", uk: "Мінімум (Dock)"),
        ToolsPlacement::CaelestiaVertical => t!("Вертикально (Caelestia)", "Caelestia vertical", es: "Vertical Caelestia", de: "Vertikal (Caelestia)", fr: "Vertical (Caelestia)", tw: "Caelestia 垂直", uk: "Вертикально (Caelestia)"),
    }
}

fn start_name(v: StartMenuKind) -> &'static str {
    match v {
        StartMenuKind::Win11 => "Windows 11",
        StartMenuKind::Win7 => "Windows 7",
        StartMenuKind::WinXpCascade => "Windows XP",
        StartMenuKind::Mac => "Mac",
        StartMenuKind::Metro => "Metro",
    }
}

fn start_logo_name(v: StartLogoKind) -> &'static str {
    match v {
        StartLogoKind::Win11 => "Windows 11",
        StartLogoKind::Win8Perspective => "Windows 8 / 10",
        StartLogoKind::Win7Orb => "Windows 7 Orb",
        StartLogoKind::WinXpPill => "Windows XP",
        StartLogoKind::Win98Flag => "Windows 98",
        StartLogoKind::Mac => "Mac",
        StartLogoKind::Terminal => "Terminal",
        StartLogoKind::Minimal => "Minimal",
    }
}

fn start_hot_corner_name(hot_corner: bool) -> &'static str {
    if hot_corner {
        t!("Скрыта (горячий угол Win8)", "Hidden (Win8 hot corner)", es: "Oculto (esquina activa Win8)", de: "Ausgeblendet (Win8-Ecke)", fr: "Masqué (coin actif Win8)", zh: "隐藏（Win8 热角）", tw: "隱藏（Win8 熱角）", uk: "Прихована (гарячий кут Win8)")
    } else {
        t!("Всегда видна", "Always visible", es: "Siempre visible", de: "Immer sichtbar", fr: "Toujours visible", zh: "始终显示", tw: "永遠顯示", uk: "Завжди видима")
    }
}

fn start_pill_text_name(show_text: bool) -> &'static str {
    if show_text {
        t!("Значок и текст", "Icon & text", es: "Ícono y texto", de: "Symbol & Text", fr: "Icône et texte", zh: "图标和文字", tw: "圖示與文字", uk: "Значок і текст")
    } else {
        t!("Только значок", "Icon only", es: "Solo ícono", de: "Nur Symbol", fr: "Icône seule", zh: "仅图标", tw: "僅圖示", uk: "Лише значок")
    }
}

fn taskbar_apps_name(v: TaskbarAppsStyle) -> &'static str {
    match v {
        TaskbarAppsStyle::IconOnly => t!("Только значки", "Icons only", es: "Solo íconos", de: "Nur Symbole", fr: "Icônes seules", zh: "仅图标", tw: "僅圖示", uk: "Лише значки"),
        TaskbarAppsStyle::WideTextButtons => t!("Широкие кнопки с текстом (XP)", "Wide text buttons (XP)", es: "Botones anchos con texto (XP)", de: "Breite Textschaltflächen (XP)", fr: "Boutons larges avec texte (XP)", zh: "宽文本按钮（XP）", tw: "寬文字按鈕（XP）", uk: "Широкі кнопки з текстом (XP)"),
    }
}

fn layout_name(v: BarLayoutMode) -> &'static str {
    match v {
        BarLayoutMode::FullWidth => t!("Во всю ширину", "Full width", es: "Barra completa", de: "Volle Breite", fr: "Pleine largeur", tw: "全寬", uk: "На всю ширину"),
        BarLayoutMode::FloatingDock => t!("Плавающий док", "Floating dock", es: "Dock flotante", de: "Schwebendes Dock", fr: "Dock flottant", tw: "浮動 Dock", uk: "Плавучий док"),
        BarLayoutMode::MacDock => "Mac Dock",
        BarLayoutMode::TopStrip => t!("Верхняя полоса", "Top strip", es: "Barra superior", de: "Obere Leiste", fr: "Bande supérieure", tw: "頂部橫條", uk: "Верхня смуга"),
        BarLayoutMode::VerticalRail => t!("Боковая панель", "Vertical rail", es: "Riel vertical", de: "Vertikale Leiste", fr: "Barre verticale", tw: "側邊直欄", uk: "Бічна панель"),
    }
}

fn surface_name(v: BarSurfaceKind) -> &'static str {
    match v {
        BarSurfaceKind::Frosted => t!("Матовая", "Frosted", es: "Esmerilada", de: "Mattiert", fr: "Dépolie", tw: "霧面", uk: "Матова"),
        BarSurfaceKind::Solid => t!("Сплошная", "Solid", es: "Plana", de: "Einfarbig", fr: "Unie", tw: "純色", uk: "Суцільна"),
        BarSurfaceKind::Win98Bevel => "Win98",
        BarSurfaceKind::WinXpLuna => "WinXP Luna",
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

fn start_logo_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().start_logo;
    format_with_badge(start_logo_name(eff), ov.start_logo.is_some())
}

fn start_pill_text_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().start_pill_show_text;
    format_with_badge(start_pill_text_name(eff), ov.start_pill_show_text.is_some())
}

fn start_hot_corner_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().start_button_hot_corner;
    format_with_badge(start_hot_corner_name(eff), ov.start_button_hot_corner.is_some())
}

fn taskbar_apps_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved_bar().taskbar_apps_style;
    format_with_badge(taskbar_apps_name(eff), ov.taskbar_apps_style.is_some())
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
        note(t!("Нет изменённых параметров пресета.", "No preset overrides to reset.", es: "No hay cambios respecto al preset.", de: "Keine Vorlagen-Überschreibungen zum Zurücksetzen.", fr: "Aucune personnalisation à réinitialiser.", tw: "沒有可重設的預設覆寫。", uk: "Немає змінених параметрів пресету.").into());
        return false;
    }
    if st::try_reset_overrides_to_preset().is_err() {
        super::write_denied_note();
        return false;
    }
    st::broadcast();
    note(t!("Параметры восстановлены к пресету.", "Restored settings to the active preset.", es: "Personalizaciones restauradas al preset.", de: "Einstellungen auf Vorlage zurückgesetzt.", fr: "Paramètres rétablis au préréglage.", tw: "已將設定還原為目前預設。", uk: "Параметри відновлено до пресету.").into());
    true
}

fn picker_for<T: Copy + PartialEq>(opts: &[T], name: fn(T) -> &'static str, cur: Option<T>) -> (Vec<String>, Option<usize>) {
    let mut labels = vec![from_preset_choice()];
    labels.extend(opts.iter().map(|&v| name(v).to_string()));
    let idx = cur.and_then(|v| opts.iter().position(|&x| x == v)).map_or(0, |i| i + 1);
    (labels, Some(idx))
}

fn apply_opt<T: Copy>(slot: &mut Option<T>, opts: &[T], index: usize) -> bool {
    if index == 0 { *slot = None; return true; }
    let Some(&v) = opts.get(index - 1) else { return false };
    *slot = Some(v);
    true
}

impl PresetOverride {
    pub(crate) fn choices_for(self, ov: &UserOverrides) -> (Vec<String>, Option<usize>) {
        match self {
            ToolsPlacement => picker_for(&TOOLS_OPTS, tools_name, ov.tools_placement),
            StartMenu => picker_for(&START_OPTS, start_name, ov.start_mode),
            StartLogo => picker_for(&START_LOGO_OPTS, start_logo_name, ov.start_logo),
            StartPillText => picker_for(&START_PILL_TEXT_OPTS, start_pill_text_name, ov.start_pill_show_text),
            StartHotCorner => picker_for(&START_HOT_CORNER_OPTS, start_hot_corner_name, ov.start_button_hot_corner),
            TaskbarApps => picker_for(&TASKBAR_APPS_OPTS, taskbar_apps_name, ov.taskbar_apps_style),
            BarLayout => picker_for(&LAYOUT_OPTS, layout_name, ov.layout_mode),
            BarSurface => picker_for(&SURFACE_OPTS, surface_name, ov.bar_surface),
        }
    }

    pub(crate) fn apply_to(self, ov: &mut UserOverrides, index: usize) -> bool {
        match self {
            ToolsPlacement => apply_opt(&mut ov.tools_placement, &TOOLS_OPTS, index),
            StartMenu => apply_opt(&mut ov.start_mode, &START_OPTS, index),
            StartLogo => apply_opt(&mut ov.start_logo, &START_LOGO_OPTS, index),
            StartPillText => apply_opt(&mut ov.start_pill_show_text, &START_PILL_TEXT_OPTS, index),
            StartHotCorner => apply_opt(&mut ov.start_button_hot_corner, &START_HOT_CORNER_OPTS, index),
            TaskbarApps => apply_opt(&mut ov.taskbar_apps_style, &TASKBAR_APPS_OPTS, index),
            BarLayout => apply_opt(&mut ov.layout_mode, &LAYOUT_OPTS, index),
            BarSurface => apply_opt(&mut ov.bar_surface, &SURFACE_OPTS, index),
        }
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
        t!("Без изменений", "No changes", es: "Sin cambios", de: "Keine Änderungen", fr: "Aucun changement", tw: "無變更", uk: "Без змін")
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
    let mut rows = vec![
        Row::Header(t!("Настройка пресета", "Preset overrides", es: "Personalización del preset", de: "Vorlagen-Anpassungen", fr: "Personnalisation du préréglage", tw: "預設覆寫", uk: "Налаштування пресету").into()),
        Row::Cycle(t!("Расположение инструментов", "Tools placement", es: "Posición de herramientas", de: "Werkzeugposition", fr: "Position des outils", tw: "工具位置", uk: "Розташування інструментів").into(), tools_value, Op::PresetOverride(ToolsPlacement)),
        Row::Cycle(t!("Стиль меню «Пуск»", "Start menu style", es: "Estilo de Menú Inicio", de: "Startmenü-Stil", fr: "Style du menu Démarrer", tw: "開始功能表樣式", uk: "Стиль меню «Пуск»").into(), start_value, Op::PresetOverride(StartMenu)),
        Row::Cycle(t!("Кнопка «Пуск»", "Start button", es: "Botón Inicio", de: "Start-Schaltfläche", fr: "Bouton Démarrer", tw: "開始按鈕", uk: "Кнопка «Пуск»").into(), start_logo_value, Op::PresetOverride(StartLogo)),
        Row::Cycle(t!("Подпись кнопки «Пуск»", "Start button label", es: "Etiqueta en botón Inicio", de: "Start-Schaltflächen-Text", fr: "Libellé du bouton Démarrer", zh: "开始按钮标签", tw: "開始按鈕標籤", uk: "Підпис кнопки «Пуск»").into(), start_pill_text_value, Op::PresetOverride(StartPillText)),
        Row::Cycle(t!("Видимость кнопки «Пуск»", "Start button visibility", es: "Visibilidad del botón Inicio", de: "Sichtbarkeit der Start-Schaltfläche", fr: "Visibilité du bouton Démarrer", zh: "开始按钮可见性", tw: "開始按鈕顯示方式", uk: "Видимість кнопки «Пуск»").into(), start_hot_corner_value, Op::PresetOverride(StartHotCorner)),
        Row::Cycle(t!("Кнопки приложений на панели", "Taskbar app buttons", es: "Botones de apps en barra", de: "Taskleisten-App-Schaltflächen", fr: "Boutons d’applications", zh: "任务栏应用按钮", tw: "工作列應用程式按鈕", uk: "Кнопки програм на панелі").into(), taskbar_apps_value, Op::PresetOverride(TaskbarApps)),
        Row::Cycle(t!("Режим панели задач", "Taskbar layout mode", es: "Modo de barra", de: "Taskleisten-Modus", fr: "Mode de la barre", tw: "工作列版面模式", uk: "Режим панелі завдань").into(), layout_value, Op::PresetOverride(BarLayout)),
        Row::Cycle(t!("Поверхность панели задач", "Taskbar surface", es: "Superficie de barra", de: "Taskleisten-Oberfläche", fr: "Surface de la barre", tw: "工作列外觀材質", uk: "Поверхня панелі завдань").into(), surface_value, Op::PresetOverride(BarSurface)),
    ];
    rows.extend(super::era_variants_ui::rows());
    rows.extend([
        Row::Hint(
            Box::new(Row::Switch(
                t!("Сохранять настройки при смене темы", "Keep customizations when switching themes", es: "Mantener personalizaciones al cambiar de tema", de: "Anpassungen beim Themenwechsel behalten", fr: "Conserver les personnalisations au changement de thème", tw: "切換佈景主題時保留自訂設定", uk: "Зберігати налаштування при зміні теми").into(),
                keep_overrides_switch,
                Op::KeepOverrides,
            )),
            t!("Выкл. по умолчанию: смена темы применяет новый пресет целиком", "Off by default: switching themes applies the new preset cleanly", es: "Apagado por defecto: cambiar de tema aplica el nuevo preset completo", de: "Standardmäßig aus: Ein Themenwechsel übernimmt die neue Vorlage vollständig", fr: "Désactivé par défaut : changer de thème applique entièrement le nouveau préréglage", tw: "預設關閉：切換佈景主題時會完整套用新預設", uk: "Вимк. за замовчуванням: зміна теми застосовує новий пресет цілком").into(),
        ),
        Row::Item(
            t!("Сбросить к пресету", "Reset to preset", es: "Restaurar al preset", de: "Auf Vorlage zurücksetzen", fr: "Rétablir le préréglage", tw: "重設為預設值", uk: "Скинути до пресету").into(),
            reset_status.into(),
            Cmd::ResetToPreset,
        ),
    ]);
    rows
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
        let with_logo = UserOverrides { start_logo: Some(StartLogoKind::Win7Orb), ..Default::default() };
        assert!(has_any_preset_overrides(&with_logo, false));
    }

    #[test]
    fn reset_to_preset_clears_properties_and_keeps_switch_preference() {
        let ov = UserOverrides {
            keep_overrides_on_preset_switch: true,
            tools_placement: Some(ToolsPlacement::RightBeforeTray),
            start_mode: Some(StartMenuKind::Win7),
            start_logo: Some(StartLogoKind::WinXpPill),
            start_pill_show_text: Some(false),
            start_orb_protrude: Some(true),
            taskbar_apps_style: Some(TaskbarAppsStyle::WideTextButtons),
            layout_mode: Some(BarLayoutMode::FloatingDock),
            bar_surface: Some(BarSurfaceKind::Win7Aero),
            ..Default::default()
        };
        let reset = reset_overrides_in(&ov);
        assert!(reset.keep_overrides_on_preset_switch);
        assert!(!reset.has_property_overrides());
        assert_eq!(reset.tools_placement, None);
        assert_eq!(reset.start_mode, None);
        assert_eq!(reset.start_logo, None);
        assert_eq!(reset.start_pill_show_text, None);
        assert_eq!(reset.start_orb_protrude, None);
        assert_eq!(reset.taskbar_apps_style, None);
        assert_eq!(reset.layout_mode, None);
        assert_eq!(reset.bar_surface, None);
    }

    #[test]
    fn preset_override_pickers_round_trip_all_options() {
        for setting in [ToolsPlacement, StartMenu, StartLogo, StartPillText, StartHotCorner, TaskbarApps, BarLayout, BarSurface] {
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

    #[test]
    fn start_logo_picker_cycles_all_variants_and_sits_below_start_menu() {
        let mut ov = UserOverrides::default();
        let (labels, cur) = StartLogo.choices_for(&ov);
        assert_eq!(cur, Some(0));
        assert_eq!(labels, ["Из пресета", "Windows 11", "Windows 8 / 10", "Windows 7 Orb", "Windows XP", "Windows 98", "Mac", "Terminal", "Minimal"]);
        for (idx, &expected) in START_LOGO_OPTS.iter().enumerate() {
            assert!(StartLogo.apply_to(&mut ov, idx + 1));
            assert_eq!(ov.start_logo, Some(expected));
        }
        assert!(StartLogo.apply_to(&mut ov, 0));
        assert_eq!(ov.start_logo, None);

        let r = rows();
        let menu_pos = r.iter().position(|row| matches!(row, Row::Cycle(_, _, Op::PresetOverride(StartMenu)))).unwrap();
        let logo_pos = r.iter().position(|row| matches!(row, Row::Cycle(_, _, Op::PresetOverride(StartLogo)))).unwrap();
        assert_eq!(logo_pos, menu_pos + 1);
    }

    #[test]
    fn start_menu_picker_cycles_winxp_cascade_and_all_variants() {
        let mut ov = UserOverrides::default();
        let (labels, cur) = StartMenu.choices_for(&ov);
        assert_eq!(cur, Some(0));
        assert_eq!(labels, ["Из пресета", "Windows 11", "Windows 7", "Windows XP", "Mac", "Metro"]);
        for (idx, &expected) in START_OPTS.iter().enumerate() {
            assert!(StartMenu.apply_to(&mut ov, idx + 1));
            assert_eq!(ov.start_mode, Some(expected));
        }
        assert!(StartMenu.apply_to(&mut ov, 0));
        assert_eq!(ov.start_mode, None);
    }
}
