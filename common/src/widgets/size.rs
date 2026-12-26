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
            Size::One => crate::t!("1×1 — компактный", "1×1 — compact", ja: "1×1 — コンパクト", pt: "1×1 — compacto", zh: "1×1 — 紧凑", es: "1×1 — compacto", de: "1×1 — kompakt", fr: "1×1 — compact", tr: "1×1 — kompakt", tw: "1×1 — 精簡", ko: "1×1 — 컴팩트", uk: "1×1 — компактний"),
            Size::Wide => crate::t!("2×1 — широкий", "2×1 — wide", ja: "2×1 — ワイド", pt: "2×1 — largo", zh: "2×1 — 宽", es: "2×1 — ancho", de: "2×1 — breit", fr: "2×1 — large", tr: "2×1 — geniş", tw: "2×1 — 寬版", ko: "2×1 — 와이드", uk: "2×1 — широкий"),
            Size::Tall => crate::t!("2×2 — большой", "2×2 — large", ja: "2×2 — ラージ", pt: "2×2 — grande", zh: "2×2 — 大", es: "2×2 — grande", de: "2×2 — groß", fr: "2×2 — grand", tr: "2×2 — büyük", tw: "2×2 — 大型", ko: "2×2 — 라지", uk: "2×2 — великий"),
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
            FocusMode::Work => crate::t!("Фокус 25 мин", "Focus 25 min", ja: "フォーカス 25 分", pt: "Foco 25 min", zh: "专注 25 分钟", es: "Enfoque 25 min", de: "Fokus 25 Min.", fr: "Concentration 25 min", tr: "Odak 25 dk", tw: "專注 25 分鐘", ko: "집중 25분", uk: "Фокус 25 хв"),
            FocusMode::ShortBreak => crate::t!("Перерыв 5 мин", "Break 5 min", ja: "休憩 5 分", pt: "Pausa 5 min", zh: "休息 5 分钟", es: "Descanso 5 min", de: "Pause 5 Min.", fr: "Pause 5 min", tr: "Mola 5 dk", tw: "休息 5 分鐘", ko: "휴식 5분", uk: "Перерва 5 хв"),
            FocusMode::LongBreak => crate::t!("Долгий перерыв 15 мин", "Long break 15 min", ja: "長い休憩 15 分", pt: "Pausa longa 15 min", zh: "长休息 15 分钟", es: "Descanso largo 15 min", de: "Lange Pause 15 Min.", fr: "Longue pause 15 min", tr: "Uzun mola 15 dk", tw: "長休息 15 分鐘", ko: "긴 휴식 15분", uk: "Довга перерва 15 хв"),
            FocusMode::Stopwatch => crate::t!("Секундомер", "Stopwatch", ja: "ストップウォッチ", pt: "Cronômetro", zh: "秒表", es: "Cronómetro", de: "Stoppuhr", fr: "Chronomètre", tr: "Kronometre", tw: "碼錶", ko: "스톱워치", uk: "Секундомір"),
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
            PrayerMethod::UmmAlQura => crate::t!("Умм аль-Кура (18,5°, Иша +90 мин)", "Umm al-Qura (18.5°, Isha +90 min)", ja: "ウム・アル＝クラ (18.5°、イシャー +90 分)", pt: "Umm al-Qura (18,5°, Isha +90 min)", zh: "乌姆古拉（18.5°，宵礼 +90 分钟）", es: "Umm al-Qura (18,5°, Isha +90 min)", de: "Umm al-Qura (18,5°, Ischa +90 Min.)", fr: "Umm al-Qura (18,5°, Isha +90 min)", tr: "Ümmü'l-Kura (18,5°, Yatsı +90 dk)", tw: "烏姆古拉（18.5°，宵禮 +90 分鐘）", ko: "움 알쿠라(18.5°, 이샤 +90분)", uk: "Умм аль-Кура (18,5°, Іша +90 хв)"),
            PrayerMethod::Egyptian => crate::t!("Египет (19,5°/17,5°)", "Egyptian (19.5°/17.5°)", ja: "エジプト (19.5°/17.5°)", pt: "Egito (19,5°/17,5°)", zh: "埃及（19.5°/17.5°）", es: "Egipto (19,5°/17,5°)", de: "Ägypten (19,5°/17,5°)", fr: "Égypte (19,5°/17,5°)", tr: "Mısır (19,5°/17,5°)", tw: "埃及（19.5°/17.5°）", ko: "이집트(19.5°/17.5°)", uk: "Єгипет (19,5°/17,5°)"),
            PrayerMethod::Isna => "ISNA (15°/15°)",
            PrayerMethod::Karachi => crate::t!("Карачи (18°/18°, ханафитский аср)", "Karachi (18°/18°, Hanafi Asr)", ja: "カラチ (18°/18°、ハナフィー法学のアスル)", pt: "Karachi (18°/18°, Asr hanafita)", zh: "卡拉奇（18°/18°，哈乃斐晡礼）", es: "Karachi (18°/18°, Asr hanafí)", de: "Karatschi (18°/18°, hanafitisches Asr)", fr: "Karachi (18°/18°, Asr hanafite)", tr: "Karaçi (18°/18°, Hanefi ikindi)", tw: "喀拉蚩（18°/18°，哈乃斐晡禮）", ko: "카라치(18°/18°, 하나피 아스르)", uk: "Карачі (18°/18°, ханафітський аср)"),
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
