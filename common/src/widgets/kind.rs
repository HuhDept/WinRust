//! Built-in desktop widget identities and localized names.

/// Number of built-in widgets.
pub const COUNT: usize = 14;

/// A desktop widget on the shared grid, in the order used by `Cfg::widgets`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Clock = 0,
    Weather = 1,
    System = 2,
    Storage = 3,
    Battery = 4,
    Media = 5,
    Calendar = 6,
    Focus = 7,
    Notes = 8,
    Apps = 9,
    ScreenTime = 10,
    Cleanup = 11,
    GitHub = 12,
    Prayer = 13,
}

pub const ALL: [Kind; COUNT] = [
    Kind::Clock,
    Kind::Weather,
    Kind::System,
    Kind::Storage,
    Kind::Battery,
    Kind::Media,
    Kind::Calendar,
    Kind::Focus,
    Kind::Notes,
    Kind::Apps,
    Kind::ScreenTime,
    Kind::Cleanup,
    Kind::GitHub,
    Kind::Prayer,
];

impl Kind {
    /// Stable key used in `widgets.txt`.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Clock => "clock",
            Kind::Weather => "weather",
            Kind::System => "system",
            Kind::Storage => "storage",
            Kind::Battery => "battery",
            Kind::Media => "media",
            Kind::Calendar => "calendar",
            Kind::Focus => "focus",
            Kind::Notes => "notes",
            Kind::Apps => "apps",
            Kind::ScreenTime => "screentime",
            Kind::Cleanup => "cleanup",
            Kind::GitHub => "github",
            Kind::Prayer => "prayer",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn parse(s: &str) -> Option<Kind> {
        ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(s.trim()))
    }

    /// Name shown in the settings list and window captions.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Clock => crate::t!("Часы", "Clock", ja: "時計", pt: "Relógio", zh: "时钟", es: "Reloj", de: "Uhr", fr: "Horloge", tr: "Saat", tw: "時鐘", ko: "시계", uk: "Годинник"),
            Kind::Weather => crate::t!("Погода", "Weather", ja: "天気", pt: "Clima", zh: "天气", es: "Tiempo", de: "Wetter", fr: "Météo", tr: "Hava durumu", tw: "天氣", ko: "날씨", uk: "Погода"),
            Kind::System => crate::t!("Система", "System", ja: "システム", pt: "Sistema", zh: "系统", es: "Sistema", de: "System", fr: "Système", tr: "Sistem", tw: "系統", ko: "시스템", uk: "Система"),
            Kind::Storage => crate::t!("Диск", "Storage", ja: "ストレージ", pt: "Armazenamento", zh: "存储", es: "Almacenamiento", de: "Speicher", fr: "Stockage", tr: "Depolama", tw: "儲存空間", ko: "저장소", uk: "Диск"),
            Kind::Battery => crate::t!("Батарея", "Battery", ja: "バッテリー", pt: "Bateria", zh: "电池", es: "Batería", de: "Akku", fr: "Batterie", tr: "Pil", tw: "電池", ko: "배터리", uk: "Батарея"),
            Kind::Media => crate::t!("Медиа", "Media", ja: "メディア", pt: "Mídia", zh: "媒体", es: "Multimedia", de: "Medien", fr: "Médias", tr: "Medya", tw: "媒體", ko: "미디어", uk: "Медіа"),
            Kind::Calendar => crate::t!("Календарь", "Calendar", ja: "カレンダー", pt: "Calendário", zh: "日历", es: "Calendario", de: "Kalender", fr: "Calendrier", tr: "Takvim", tw: "行事曆", ko: "달력", uk: "Календар"),
            Kind::Focus => crate::t!("Фокус", "Focus", ja: "フォーカス", pt: "Foco", zh: "专注", es: "Enfoque", de: "Fokus", fr: "Concentration", tr: "Odak", tw: "專注", ko: "집중", uk: "Фокус"),
            Kind::Notes => crate::t!("Заметки", "Notes", ja: "メモ", pt: "Notas", zh: "笔记", es: "Notas", de: "Notizen", fr: "Notes", tr: "Notlar", tw: "筆記", ko: "메모", uk: "Нотатки"),
            Kind::Apps => crate::t!("Приложения", "Apps", ja: "アプリ", pt: "Apps", zh: "应用", es: "Apps", de: "Apps", fr: "Applications", tr: "Uygulamalar", tw: "應用程式", ko: "앱", uk: "Програми"),
            Kind::ScreenTime => crate::t!("Экранное время", "Screen time", ja: "スクリーン タイム", pt: "Tempo de tela", zh: "屏幕使用时间", es: "Tiempo de pantalla", de: "Bildschirmzeit", fr: "Temps d’écran", tr: "Ekran süresi", tw: "螢幕使用時間", ko: "화면 사용 시간", uk: "Екранний час"),
            Kind::Cleanup => crate::t!("Очистка", "Cleanup", ja: "クリーンアップ", pt: "Limpeza", zh: "清理", es: "Limpieza", de: "Bereinigung", fr: "Nettoyage", tr: "Temizlik", tw: "清理", ko: "정리", uk: "Очищення"),
            Kind::GitHub => "GitHub",
            Kind::Prayer => crate::t!("Намаз", "Prayer times", ja: "礼拝時刻", pt: "Horários de oração", zh: "礼拜时间", es: "Horarios de oración", de: "Gebetszeiten", fr: "Heures de prière", tr: "Namaz vakitleri", tw: "禮拜時間", ko: "예배 시간", uk: "Час намазу"),
        }
    }
}
