//! Shared widget footprint, focus mode and temperature unit enums.

/// Card footprint on the shared grid: 1x1, 2x1 or 2x2.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    One,
    Wide,
    Tall,
}

pub const SIZES: [Size; 3] = [Size::One, Size::Wide, Size::Tall];

impl Size {
    pub fn cols(self) -> i32 {
        match self {
            Size::One => 1,
            Size::Wide | Size::Tall => 2,
        }
    }

    pub fn rows(self) -> i32 {
        match self {
            Size::One | Size::Wide => 1,
            Size::Tall => 2,
        }
    }

    /// "1x1", "2x1" or "2x2".
    pub fn name(self) -> &'static str {
        match self {
            Size::One => "1x1",
            Size::Wide => "2x1",
            Size::Tall => "2x2",
        }
    }

    /// Localized size label for menus and settings rows.
    pub fn title(self) -> &'static str {
        match self {
            Size::One => crate::tr!("common_lib.widget_k_1_1_compact"),
            Size::Wide => crate::tr!("common_lib.widget_k_2_1_wide"),
            Size::Tall => crate::tr!("common_lib.widget_k_2_2_large"),
        }
    }

    pub fn parse(s: &str) -> Option<Size> {
        match s.trim().to_ascii_lowercase().as_str() {
            "1x1" | "small" | "one" | "0" => Some(Size::One),
            "2x1" | "wide" | "1" => Some(Size::Wide),
            "2x2" | "tall" | "large" | "2" => Some(Size::Tall),
            _ => None,
        }
    }
}

/// Timer mode of the Focus widget.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FocusMode {
    Work,
    ShortBreak,
    LongBreak,
    Stopwatch,
}

pub const FOCUS_MODES: [FocusMode; 4] = [FocusMode::Work, FocusMode::ShortBreak, FocusMode::LongBreak, FocusMode::Stopwatch];

impl FocusMode {
    pub fn name(self) -> &'static str {
        match self {
            FocusMode::Work => "work",
            FocusMode::ShortBreak => "short",
            FocusMode::LongBreak => "long",
            FocusMode::Stopwatch => "stopwatch",
        }
    }

    pub fn parse(s: &str) -> FocusMode {
        match s.trim().to_ascii_lowercase().as_str() {
            "short" | "break" | "5" => FocusMode::ShortBreak,
            "long" | "15" => FocusMode::LongBreak,
            "stopwatch" | "sw" => FocusMode::Stopwatch,
            _ => FocusMode::Work,
        }
    }

    /// Seconds in a countdown mode; 0 for the stopwatch.
    pub fn secs(self) -> u32 {
        match self {
            FocusMode::Work => 25 * 60,
            FocusMode::ShortBreak => 5 * 60,
            FocusMode::LongBreak => 15 * 60,
            FocusMode::Stopwatch => 0,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            FocusMode::Work => crate::tr!("common_lib.widget_focus_25_min"),
            FocusMode::ShortBreak => crate::tr!("common_lib.widget_break_5_min"),
            FocusMode::LongBreak => crate::tr!("common_lib.widget_long_break_15_min"),
            FocusMode::Stopwatch => crate::tr!("common_lib.widget_stopwatch"),
        }
    }
}

/// Calculation convention of the Prayer Times widget.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PrayerMethod {
    Mwl,
    UmmAlQura,
    Egyptian,
    Isna,
    Karachi,
}

pub const PRAYER_METHODS: [PrayerMethod; 5] = [PrayerMethod::Mwl, PrayerMethod::UmmAlQura, PrayerMethod::Egyptian, PrayerMethod::Isna, PrayerMethod::Karachi];

impl PrayerMethod {
    pub fn name(self) -> &'static str {
        match self {
            PrayerMethod::Mwl => "mwl",
            PrayerMethod::UmmAlQura => "makkah",
            PrayerMethod::Egyptian => "egypt",
            PrayerMethod::Isna => "isna",
            PrayerMethod::Karachi => "karachi",
        }
    }

    pub fn parse(s: &str) -> PrayerMethod {
        match s.trim().to_ascii_lowercase().as_str() {
            "makkah" | "umm" | "ummalqura" | "umm-al-qura" => PrayerMethod::UmmAlQura,
            "egypt" | "egyptian" => PrayerMethod::Egyptian,
            "isna" | "north-america" => PrayerMethod::Isna,
            "karachi" | "hanafi" => PrayerMethod::Karachi,
            _ => PrayerMethod::Mwl,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            PrayerMethod::Mwl => "Muslim World League (18°/17°)",
            PrayerMethod::UmmAlQura => crate::tr!("common_lib.widget_umm_al_qura_18_5_isha_90_min"),
            PrayerMethod::Egyptian => crate::tr!("common_lib.widget_egyptian_19_5_17_5"),
            PrayerMethod::Isna => "ISNA (15°/15°)",
            PrayerMethod::Karachi => crate::tr!("common_lib.widget_karachi_18_18_hanafi_asr"),
        }
    }
}

/// Temperature unit shown by the Weather widget.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Units {
    Celsius,
    Fahrenheit,
}

impl Units {
    pub fn parse(s: &str) -> Units {
        match s.trim().to_ascii_lowercase().as_str() {
            "f" | "fahrenheit" | "°f" => Units::Fahrenheit,
            _ => Units::Celsius,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Units::Celsius => "c",
            Units::Fahrenheit => "f",
        }
    }
}
