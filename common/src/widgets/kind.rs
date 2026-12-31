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
            Kind::Clock => crate::tr!("common_lib.widget_clock"),
            Kind::Weather => crate::tr!("common_lib.widget_weather"),
            Kind::System => crate::tr!("common_lib.widget_system"),
            Kind::Storage => crate::tr!("common_lib.widget_storage"),
            Kind::Battery => crate::tr!("common_lib.widget_battery"),
            Kind::Media => crate::tr!("common_lib.widget_media"),
            Kind::Calendar => crate::tr!("common_lib.widget_calendar"),
            Kind::Focus => crate::tr!("common_lib.widget_focus"),
            Kind::Notes => crate::tr!("common_lib.widget_notes"),
            Kind::Apps => crate::tr!("common_lib.widget_apps"),
            Kind::ScreenTime => crate::tr!("common_lib.widget_screen_time"),
            Kind::Cleanup => crate::tr!("common_lib.widget_cleanup"),
            Kind::GitHub => "GitHub",
            Kind::Prayer => crate::tr!("common_lib.widget_prayer_times"),
        }
    }
}
