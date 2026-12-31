//! Shared Jalali (Solar Hijri / Persian) calendar conversion and user preferences.
//!
//! Pure arithmetic conversion (no Windows API dependencies for math), based on
//! Kazimierz M. Borkowski's astronomical-aligned break table covering Jalali
//! years `-61..=3177`.
//!
//! Preferences live in `%ProgramData%\WinRust\calendar.txt` (`key=value`):
//! - `mode=auto|gregorian|jalali|both-jalali|both-greg`
//! - `persian_digits=true|false`
//! - `clock=auto|on|off`
//! - `explorer=auto|on|off`

use crate::{launch, style};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed},
};

/// A date in the Jalali (Solar Hijri) calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct JalaliDate {
    pub year: i32,
    /// Month number `1..=12` (Farvardin = 1, Esfand = 12).
    pub month: u8,
    /// Day of month `1..=31`.
    pub day: u8,
}

/// Persian names of the 12 Jalali months (`month - 1`).
pub const MONTH_NAMES: [&str; 12] = [
    "فروردین",
    "اردیبهشت",
    "خرداد",
    "تیر",
    "مرداد",
    "شهریور",
    "مهر",
    "آبان",
    "آذر",
    "دی",
    "بهمن",
    "اسفند",
];

/// Full Persian weekday names indexed Monday = 0 .. Sunday = 6 (matching `week_rule().first_day`).
pub const WEEKDAY_NAMES: [&str; 7] = [
    "دوشنبه",
    "سه‌شنبه",
    "چهارشنبه",
    "پنج‌شنبه",
    "جمعه",
    "شنبه",
    "یک‌شنبه",
];

/// Single-letter Persian weekday initials indexed Monday = 0 .. Sunday = 6.
pub const WEEKDAY_INITIALS: [&str; 7] = ["د", "س", "چ", "پ", "ج", "ش", "ی"];

/// Borkowski break years defining leap-year pattern shifts (matches official Iranian calendar,
/// including the 5-year leap gap 1403 -> 1408).
const BREAKS: [i32; 20] = [
    -61, 9, 38, 199, 426, 686, 756, 818, 1111, 1181, 1210, 1635, 2060, 2097, 2192, 2262, 2324,
    2394, 2456, 3178,
];

fn jal_cal(jy: i32) -> (i32, i32, i32) {
    let bl = BREAKS.len();
    let gy = jy + 621;
    let mut leap_j = -14;
    let mut jp = BREAKS[0];
    let mut jump = 0;

    for i in 1..bl {
        let jm = BREAKS[i];
        jump = jm - jp;
        if jy < jm {
            break;
        }
        leap_j = leap_j + (jump / 33) * 8 + (jump % 33) / 4;
        jp = jm;
    }

    let mut n = jy - jp;
    leap_j = leap_j + (n / 33) * 8 + ((n % 33) + 3) / 4;
    if (jump % 33) == 4 && jump - n == 4 {
        leap_j += 1;
    }

    let leap_g = (gy / 4) - (((gy / 100) + 1) * 3) / 4 - 150;
    let march = 20 + leap_j - leap_g;

    if jump - n < 6 {
        n = n - jump + ((jump + 4) / 33) * 33;
    }
    let mut leap = (((n + 1) % 33) - 1) % 4;
    if leap == -1 {
        leap = 4;
    }
    (leap, gy, march)
}

/// Converts a proleptic Gregorian date `(y, m, d)` to a Julian Day Number.
pub fn g2d(gy: i32, gm: i32, gd: i32) -> i32 {
    let mut d = ((gy + (gm - 8) / 6 + 100_100) * 1461) / 4
        + (153 * ((gm + 9) % 12) + 2) / 5
        + gd
        - 34_840_408;
    d = d - (((gy + 100_100 + (gm - 8) / 6) / 100) * 3) / 4 + 752;
    d
}

/// Converts a Julian Day Number to a proleptic Gregorian date `(y, m, d)`.
pub fn d2g(jdn: i32) -> (i32, i32, i32) {
    let mut j = 4 * jdn + 139_361_631;
    j = j + (((4 * jdn + 183_187_720) / 146_097) * 3) / 4 * 4 - 3908;
    let i = ((j % 1461) / 4) * 5 + 308;
    let gd = (i % 153) / 5 + 1;
    let gm = ((i / 153) % 12) + 1;
    let gy = (j / 1461) - 100_100 + (8 - gm) / 6;
    (gy, gm, gd)
}

/// Converts a Jalali date `(jy, jm, jd)` to a Julian Day Number.
pub fn j2d(jy: i32, jm: i32, jd: i32) -> i32 {
    let (_, gy, march) = jal_cal(jy);
    g2d(gy, 3, march) + (jm - 1) * 31 - (jm / 7) * (jm - 7) + jd - 1
}

/// Converts a Julian Day Number to a Jalali date.
pub fn d2j(jdn: i32) -> JalaliDate {
    let gy = d2g(jdn).0;
    let mut jy = gy - 621;
    let (leap, _, march) = jal_cal(jy);
    let jdn1f = g2d(gy, 3, march);
    let mut k = jdn - jdn1f;
    if k >= 0 {
        if k <= 185 {
            let jm = 1 + k / 31;
            let jd = (k % 31) + 1;
            return JalaliDate { year: jy, month: jm as u8, day: jd as u8 };
        }
        k -= 186;
    } else {
        jy -= 1;
        k += 179;
        if leap == 1 {
            k += 1;
        }
    }
    let jm = 7 + k / 30;
    let jd = (k % 30) + 1;
    JalaliDate { year: jy, month: jm as u8, day: jd as u8 }
}

/// Returns `true` if Jalali year `jy` is a leap year (Esfand has 30 days).
pub fn is_leap(jy: i32) -> bool {
    jal_cal(jy).0 == 0
}

/// Number of days in Jalali month `jm` (`1..=12`) of year `jy`.
pub fn month_days(jy: i32, jm: i32) -> i32 {
    match jm {
        1..=6 => 31,
        7..=11 => 30,
        12 => if is_leap(jy) { 30 } else { 29 },
        _ => 30,
    }
}

/// Converts a Gregorian `(y, m, d)` date to `JalaliDate`.
pub fn from_gregorian(y: i32, m: u32, d: u32) -> JalaliDate {
    d2j(g2d(y, m as i32, d as i32))
}

/// Converts a Jalali `(jy, jm, jd)` date to Gregorian `(y, m, d)`.
pub fn to_gregorian(jy: i32, jm: u32, jd: u32) -> (i32, u32, u32) {
    let (gy, gm, gd) = d2g(j2d(jy, jm as i32, jd as i32));
    (gy, gm as u32, gd as u32)
}

/// Converts a Gregorian `(y, m, d)` to days since `1970-01-01` (matches `topbar::lunar::days_from_civil`).
pub fn days_from_gregorian(y: i32, m: u32, d: u32) -> i32 {
    g2d(y, m as i32, d as i32) - g2d(1970, 1, 1)
}

/// Converts days since `1970-01-01` back to Gregorian `(y, m, d)`.
pub fn gregorian_from_days(days: i32) -> (i32, i32, i32) {
    d2g(days + g2d(1970, 1, 1))
}

/// Converts a Jalali `(jy, jm, jd)` date to days since `1970-01-01`.
pub fn days_from_jalali(jy: i32, jm: u32, jd: u32) -> i32 {
    j2d(jy, jm as i32, jd as i32) - g2d(1970, 1, 1)
}

/// Returns the Monday-first weekday index (`0 = Mon .. 6 = Sun`) of a Jalali date.
pub fn weekday_mon0_of_jalali(jy: i32, jm: u32, jd: u32) -> i32 {
    // 1970-01-01 was Thursday (index 3 when Monday = 0).
    (days_from_jalali(jy, jm, jd) + 3).rem_euclid(7)
}

/// Returns the Monday-first weekday index (`0 = Mon .. 6 = Sun`) of a Gregorian date.
pub fn weekday_mon0_of_gregorian(y: i32, m: u32, d: u32) -> i32 {
    (days_from_gregorian(y, m, d) + 3).rem_euclid(7)
}

/// Replaces ASCII digits `0..=9` with Persian digits `۰..=۹`.
pub fn to_persian_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32('\u{06F0}' as u32 + (c as u32 - '0' as u32)).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Formats `s` with Persian digits when `persian` is true.
pub fn digits(s: &str, persian: bool) -> String {
    if persian { to_persian_digits(s) } else { s.to_string() }
}

/// Returns the Persian month name for `jm` (`1..=12`).
pub fn month_name(jm: i32) -> &'static str {
    MONTH_NAMES[(jm.clamp(1, 12) - 1) as usize]
}

/// Formats a Jalali month title like `"دی ۱۴۰۵"`.
pub fn format_month_year(jy: i32, jm: i32, persian_digits: bool) -> String {
    let raw = format!("{} {jy}", month_name(jm));
    digits(&raw, persian_digits)
}

/// Formats a Jalali date like `"۱۰ دی ۱۴۰۵"`.
pub fn format_long(j: JalaliDate, persian_digits: bool) -> String {
    let raw = format!("{} {} {}", j.day, month_name(j.month as i32), j.year);
    digits(&raw, persian_digits)
}

/// Formats a Jalali date with Persian weekday, e.g. `"پنج‌شنبه، ۱۰ دی ۱۴۰۵"`.
pub fn format_long_with_weekday(j: JalaliDate, weekday_mon0: usize, persian_digits: bool) -> String {
    let wd = WEEKDAY_NAMES[weekday_mon0 % 7];
    let raw = format!("{wd}، {} {} {}", j.day, month_name(j.month as i32), j.year);
    digits(&raw, persian_digits)
}

/// Formats a short Jalali date `"۱۴۰۵/۱۰/۱۰"` (or `"1405/10/10"`).
pub fn format_short(j: JalaliDate, persian_digits: bool) -> String {
    let raw = format!("{:04}/{:02}/{:02}", j.year, j.month, j.day);
    digits(&raw, persian_digits)
}

/// Formats a Jalali date using `order` (`0 = ymd`, `1 = dmy`, `2 = mdy`).
pub fn format_ordered(j: JalaliDate, order: usize, persian_digits: bool) -> String {
    let raw = match order {
        1 => format!("{:02}/{:02}/{:04}", j.day, j.month, j.year),
        2 => format!("{:02}/{:02}/{:04}", j.month, j.day, j.year),
        _ => format!("{:04}/{:02}/{:02}", j.year, j.month, j.day),
    };
    digits(&raw, persian_digits)
}

// ============================================================================
// Persisted Calendar Preferences (%ProgramData%\WinRust\calendar.txt)
// ============================================================================

/// Which calendar(s) to display and which one is primary.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CalendarMode {
    /// Follow UI language: Jalali primary + Gregorian secondary for `Lang::Fa`, Gregorian only otherwise.
    #[default]
    Auto,
    /// Gregorian calendar only.
    Gregorian,
    /// Jalali calendar only.
    Jalali,
    /// Both calendars: Jalali grid primary, Gregorian date secondary.
    BothJalaliFirst,
    /// Both calendars: Gregorian grid primary, Jalali date secondary.
    BothGregFirst,
}

impl CalendarMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gregorian => "gregorian",
            Self::Jalali => "jalali",
            Self::BothJalaliFirst => "both-jalali",
            Self::BothGregFirst => "both-greg",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "gregorian" | "greg" => Self::Gregorian,
            "jalali" | "shamsi" | "persian" => Self::Jalali,
            "both-jalali" | "both_jalali" | "jalali-first" => Self::BothJalaliFirst,
            "both-greg" | "both_greg" | "greg-first" => Self::BothGregFirst,
            _ => Self::Auto,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::BothJalaliFirst,
            Self::BothJalaliFirst => Self::Jalali,
            Self::Jalali => Self::BothGregFirst,
            Self::BothGregFirst => Self::Gregorian,
            Self::Gregorian => Self::Auto,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Gregorian,
            2 => Self::Jalali,
            3 => Self::BothJalaliFirst,
            4 => Self::BothGregFirst,
            _ => Self::Auto,
        }
    }
}

/// Override for whether taskbar clock / File Explorer dates use Jalali.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TriState {
    #[default]
    Auto,
    On,
    Off,
}

impl TriState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" | "1" | "true" | "yes" => Self::On,
            "off" | "0" | "false" | "no" => Self::Off,
            _ => Self::Auto,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::On,
            2 => Self::Off,
            _ => Self::Auto,
        }
    }

    pub fn resolve(self, auto_default: bool) -> bool {
        match self {
            Self::Auto => auto_default,
            Self::On => true,
            Self::Off => false,
        }
    }
}

/// All calendar configuration options shared across `topbar`, `rust-explorer`, and `rust-settings`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CalendarConfig {
    pub mode: CalendarMode,
    pub persian_digits: bool,
    pub clock_jalali: TriState,
    pub explorer_jalali: TriState,
}

impl Default for CalendarConfig {
    fn default() -> Self {
        Self {
            mode: CalendarMode::Auto,
            persian_digits: true,
            clock_jalali: TriState::Auto,
            explorer_jalali: TriState::Auto,
        }
    }
}

impl CalendarConfig {
    /// Returns `true` when the primary calendar grid should be Jalali for `lang`.
    pub fn primary_is_jalali(self, lang: crate::Lang) -> bool {
        match self.mode {
            CalendarMode::Auto => lang == crate::Lang::Fa,
            CalendarMode::Jalali | CalendarMode::BothJalaliFirst => true,
            CalendarMode::Gregorian | CalendarMode::BothGregFirst => false,
        }
    }

    /// Returns `true` when the secondary calendar should be shown alongside the primary.
    pub fn shows_secondary(self, lang: crate::Lang) -> bool {
        match self.mode {
            CalendarMode::Auto => lang == crate::Lang::Fa,
            CalendarMode::BothJalaliFirst | CalendarMode::BothGregFirst => true,
            CalendarMode::Gregorian | CalendarMode::Jalali => false,
        }
    }

    /// Returns `true` when the taskbar clock date should be displayed in Jalali.
    pub fn use_jalali_clock(self, lang: crate::Lang) -> bool {
        self.clock_jalali.resolve(self.primary_is_jalali(lang))
    }

    /// Returns `true` when File Explorer dates should be displayed in Jalali.
    pub fn use_jalali_explorer(self, lang: crate::Lang) -> bool {
        self.explorer_jalali.resolve(self.primary_is_jalali(lang))
    }

    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                match k.trim().to_ascii_lowercase().as_str() {
                    "mode" => cfg.mode = CalendarMode::parse(v),
                    "persian_digits" => {
                        cfg.persian_digits = !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no" | "latin" | "off");
                    }
                    "clock" => cfg.clock_jalali = TriState::parse(v),
                    "explorer" => cfg.explorer_jalali = TriState::parse(v),
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn serialize(self) -> String {
        format!(
            "mode={}\npersian_digits={}\nclock={}\nexplorer={}\n",
            self.mode.as_str(),
            self.persian_digits,
            self.clock_jalali.as_str(),
            self.explorer_jalali.as_str(),
        )
    }

    fn pack(self) -> u8 {
        (self.mode as u8)
            | ((self.persian_digits as u8) << 3)
            | ((self.clock_jalali as u8) << 4)
            | ((self.explorer_jalali as u8) << 6)
    }

    fn unpack(b: u8) -> Self {
        Self {
            mode: CalendarMode::from_u8(b & 0x07),
            persian_digits: (b >> 3) & 1 != 0,
            clock_jalali: TriState::from_u8((b >> 4) & 0x03),
            explorer_jalali: TriState::from_u8((b >> 6) & 0x03),
        }
    }
}

static CAL_CFG: AtomicU8 = AtomicU8::new(u8::MAX);
static CAL_CFG_AT: AtomicU64 = AtomicU64::new(0);

fn config_file() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        if let Some(root) = std::env::var_os("WINRUST_TEST_ROOT") {
            return Some(PathBuf::from(root).join("WinRust").join("calendar.txt"));
        }
    }
    Some(PathBuf::from(launch::program_data_dir()).join("WinRust").join("calendar.txt"))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Invalidates the cached calendar configuration so the next read reloads from disk.
pub fn reload_config() {
    CAL_CFG.store(u8::MAX, Relaxed);
}

/// Reads the current calendar configuration (re-reads disk at most once per second).
pub fn config() -> CalendarConfig {
    if now_ms().saturating_sub(CAL_CFG_AT.load(Relaxed)) > 1000 {
        reload_config();
    }
    let raw = CAL_CFG.load(Relaxed);
    if raw != u8::MAX {
        return CalendarConfig::unpack(raw);
    }
    let cfg = config_file()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_else(CalendarConfig::default, |s| CalendarConfig::parse(&s));
    CAL_CFG.store(cfg.pack(), Relaxed);
    CAL_CFG_AT.store(now_ms(), Relaxed);
    cfg
}

/// Saves `cfg` atomically to `%ProgramData%\WinRust\calendar.txt` and broadcasts reload.
pub fn set_config(cfg: CalendarConfig) -> bool {
    CAL_CFG.store(cfg.pack(), Relaxed);
    CAL_CFG_AT.store(now_ms(), Relaxed);
    let ok = match config_file() {
        Some(f) => style::write_atomic_bytes(&f, cfg.serialize().as_bytes()).is_ok(),
        None => false,
    };
    if ok {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                windows_sys::Win32::UI::WindowsAndMessaging::HWND_BROADCAST,
                style::msg(),
                0,
                0,
            );
        }
    }
    ok
}

/// Convenience: whether the primary calendar grid should be Jalali right now.
pub fn primary_is_jalali() -> bool {
    config().primary_is_jalali(crate::i18n::lang())
}

/// Convenience: whether secondary calendar dates should be shown right now.
pub fn shows_secondary() -> bool {
    config().shows_secondary(crate::i18n::lang())
}

/// Convenience: whether taskbar clock date should use Jalali right now.
pub fn use_jalali_clock() -> bool {
    config().use_jalali_clock(crate::i18n::lang())
}

/// Convenience: whether File Explorer dates should use Jalali right now.
pub fn use_jalali_explorer() -> bool {
    config().use_jalali_explorer(crate::i18n::lang())
}

/// Convenience: whether Jalali calendar should render Persian digits (`۰..۹`).
pub fn persian_digits() -> bool {
    config().persian_digits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_nowruz_and_leap_dates() {
        assert_eq!(from_gregorian(2024, 3, 20), JalaliDate { year: 1403, month: 1, day: 1 });
        assert!(is_leap(1403));
        assert_eq!(month_days(1403, 12), 30);
        assert_eq!(from_gregorian(2025, 3, 20), JalaliDate { year: 1403, month: 12, day: 30 });
        assert_eq!(from_gregorian(2025, 3, 21), JalaliDate { year: 1404, month: 1, day: 1 });
        assert!(!is_leap(1404));
        assert_eq!(month_days(1404, 12), 29);
        assert_eq!(from_gregorian(2026, 3, 21), JalaliDate { year: 1405, month: 1, day: 1 });
        assert_eq!(from_gregorian(2026, 12, 31), JalaliDate { year: 1405, month: 10, day: 10 });
        assert!(!is_leap(1407));
        assert!(is_leap(1408));
    }

    #[test]
    fn roundtrip_two_centuries() {
        let start = g2d(1900, 1, 1);
        let end = g2d(2100, 12, 31);
        for jdn in start..=end {
            let j = d2j(jdn);
            assert!(j.month >= 1 && j.month <= 12);
            assert!(j.day >= 1 && j.day <= month_days(j.year, j.month as i32) as u8);
            assert_eq!(j2d(j.year, j.month as i32, j.day as i32), jdn);
        }
    }

    #[test]
    fn weekday_matches_known_dates() {
        // 2026-12-31 is Thursday (index 3 when Monday = 0).
        assert_eq!(weekday_mon0_of_gregorian(2026, 12, 31), 3);
        assert_eq!(weekday_mon0_of_jalali(1405, 10, 10), 3);
    }

    #[test]
    fn persian_digits_and_formatting() {
        let j = JalaliDate { year: 1405, month: 10, day: 10 };
        assert_eq!(format_short(j, true), "۱۴۰۵/۱۰/۱۰");
        assert_eq!(format_short(j, false), "1405/10/10");
        assert_eq!(format_long(j, true), "۱۰ دی ۱۴۰۵");
        assert_eq!(format_long_with_weekday(j, 3, true), "پنج‌شنبه، ۱۰ دی ۱۴۰۵");
    }

    #[test]
    fn config_roundtrip_and_pack() {
        let cfg = CalendarConfig {
            mode: CalendarMode::BothJalaliFirst,
            persian_digits: true,
            clock_jalali: TriState::On,
            explorer_jalali: TriState::Off,
        };
        assert_eq!(CalendarConfig::parse(&cfg.serialize()), cfg);
        assert_eq!(CalendarConfig::unpack(cfg.pack()), cfg);
        assert!(cfg.primary_is_jalali(crate::Lang::En));
        assert!(cfg.shows_secondary(crate::Lang::En));
        assert!(cfg.use_jalali_clock(crate::Lang::En));
        assert!(!cfg.use_jalali_explorer(crate::Lang::Fa));
    }
}
